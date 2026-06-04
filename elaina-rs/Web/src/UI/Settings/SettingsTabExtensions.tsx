import React from "react";
import type { AgentProfile, CapabilityDescriptor, ProviderDescriptor, SecurityGrant } from "../../Service/commandBus";
import { commandBus } from "../../Service/commandBus";
import type { SettingsTab } from "../../Service/settingsTypes";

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

// ── Capability metadata helpers ──────────────────────────────────────────

const UI_CATEGORIES: Record<string, { label: string; icon: string }> = {
  knowledge: { label: "知识与记忆", icon: "📚" },
  web: { label: "网络观测", icon: "🌐" },
  world: { label: "世界物语", icon: "📦" },
  voice: { label: "语音与听觉", icon: "🎤" },
  vision: { label: "视觉与媒体", icon: "👁️" },
  renderer: { label: "渲染效果", icon: "✨" },
  system: { label: "本地系统", icon: "⚙️" },
  plugin: { label: "插件能力", icon: "🔌" },
};

const sensitivityBadge = (sensitivity: string | undefined) => {
  if (!sensitivity) return null;
  const map: Record<string, string> = {
    safe: "bg-emerald-950/40 border-emerald-500/25 text-emerald-300",
    sensitive: "bg-amber-950/40 border-amber-500/25 text-amber-300",
    dangerous: "bg-red-950/40 border-red-500/25 text-red-300",
  };
  return (
    <span className={`px-1.5 py-0.5 rounded-full border text-[9px] font-bold ${map[sensitivity] ?? ""}`}>
      {sensitivity === "safe" ? "安全" : sensitivity === "sensitive" ? "敏感" : "危险"}
    </span>
  );
};

const agentUsableBadge = (usable: boolean) =>
  usable ? (
    <span className="px-1.5 py-0.5 rounded-full border border-purple-500/25 bg-purple-950/40 text-purple-300 text-[9px] font-bold">
      Agent 可用
    </span>
  ) : (
    <span className="px-1.5 py-0.5 rounded-full border border-zinc-500/20 bg-[var(--elaina-bg-deep)]/30 text-zinc-500 text-[9px]">
      内部
    </span>
  );

const grantBadge = (requiresGrant: boolean) =>
  requiresGrant ? (
    <span className="px-1.5 py-0.5 rounded-full border border-orange-500/25 bg-orange-950/40 text-orange-300 text-[9px] font-bold">
      需授权
    </span>
  ) : null;

const execModelBadge = (model: string | undefined) => {
  if (!model || model === "sync") return null;
  return (
    <span className="px-1.5 py-0.5 rounded-full border border-sky-500/20 bg-sky-950/30 text-sky-300 text-[9px]">
      fire & forget
    </span>
  );
};

// ── Group capabilities by ui_category ────────────────────────────────────

function groupCapabilitiesByCategory(
  caps: CapabilityDescriptor[],
): Map<string, CapabilityDescriptor[]> {
  const groups = new Map<string, CapabilityDescriptor[]>();
  for (const cap of caps) {
    const cat = cap.extra?.ui_category || "unknown";
    if (!groups.has(cat)) groups.set(cat, []);
    groups.get(cat)!.push(cap);
  }
  // Sort groups by predefined category order
  const order = ["knowledge", "web", "world", "voice", "vision", "renderer", "system", "plugin", "unknown"];
  const sorted = new Map<string, CapabilityDescriptor[]>();
  for (const key of order) {
    if (groups.has(key)) sorted.set(key, groups.get(key)!);
  }
  return sorted;
}

/// Migration marker written to localStorage after a successful merge.
/// When this key exists, migration is complete and should not run again.
const MIGRATION_MARKER = "elaina_agent_profiles_migrated_v2";

/// One-time migration: merge localStorage agent profiles into the backend,
/// verify every legacy ID was preserved, then clear localStorage.
///
/// Merge rule (enforced server-side):
/// - Same ID exists + backend is newer → keep backend
/// - Same ID exists + legacy is newer → update from legacy
/// - Missing ID → insert from legacy
async function migrateAgentProfilesToBackend(): Promise<boolean> {
  // Migration already completed
  if (localStorage.getItem(MIGRATION_MARKER)) return false;

  const legacy = loadJson<AgentProfile[]>("elaina_agent_profiles", []);
  if (legacy.length === 0) {
    // Nothing to migrate — mark done so we don't check again
    localStorage.setItem(MIGRATION_MARKER, "1");
    return false;
  }

  const legacyIds = new Set(legacy.map((p) => p.id));

  try {
    // Send all legacy profiles via protocol. The backend merge logic
    // preserves newer backend versions.
    await commandBus.migrateAgentProfilesViaProtocol(JSON.stringify(legacy));

    // Verify: every legacy ID must now exist in backend
    const { profiles: backend } = await commandBus.getAgentProfilesViaProtocol();
    const backendIds = new Set(backend.map((p) => p.id));
    const missing = [...legacyIds].filter((id) => !backendIds.has(id));

    if (missing.length > 0) {
      console.warn(
        "Agent profile migration incomplete — missing IDs:",
        missing,
        "— legacy data preserved in localStorage"
      );
      return false;
    }

    // All legacy IDs verified. Clear localStorage and set migration marker.
    localStorage.removeItem("elaina_agent_profiles");
    localStorage.setItem(MIGRATION_MARKER, "1");
    console.info(
      `Agent profiles migrated: ${legacy.length} legacy profile(s) merged into backend.`
    );
    return true;
  } catch (error) {
    // On failure, preserve localStorage so migration can retry next load
    console.warn("Agent profile migration from localStorage failed:", error);
    return false;
  }
}

export const SettingsTabExtensions: React.FC<SettingsTabExtensionsProps> = ({
  settingsTab,
  providers,
  capabilities,
  grants,
  onGrant,
  onRevoke,
}) => {
  const [agents, setAgents] = React.useState<AgentProfile[]>(() =>
    loadJson("elaina_agent_profiles", []),
  );
  const [agentsLoaded, setAgentsLoaded] = React.useState(false);
  const [activeId, setActiveId] = React.useState<string | null>(null);
  const [selectedProfileId, setSelectedProfileId] = React.useState<string>("agent.elaina.default");
  const [mcpEndpoints, setMcpEndpoints] = React.useState<McpEndpoint[]>(() =>
    loadJson("elaina_mcp_endpoints", []),
  );
  const [browserUrl, setBrowserUrl] = React.useState("https://search.brave.com/");
  const [browserCacheStatus, setBrowserCacheStatus] = React.useState("");

  // Load agent profiles from backend via protocol on mount; migrate if needed.
  React.useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const migrated = await migrateAgentProfilesToBackend();
        const result = await commandBus.getAgentProfilesViaProtocol();
        if (!cancelled) {
          setAgents(result.profiles);
          setActiveId(result.active_id ?? null);
          setAgentsLoaded(true);
          if (migrated) {
            console.info("Agent profiles migrated from localStorage to backend.");
          }
        }
      } catch (error) {
        console.warn("Failed to load agent profiles from backend:", error);
        if (!cancelled) {
          setAgentsLoaded(true);
        }
      }
    })();
    return () => { cancelled = true; };
  }, []);

  if (settingsTab !== "extensions") return null;

  const pluginCapabilities = capabilities.filter((capability) => pluginSourceFor(capability));
  const providerCount = providers.length;
  const selectedProfile = agents.find((a) => a.id === selectedProfileId);

  // Backend (Config/agent_profiles.json) is now the sole source of truth
  // for agent profiles. Each change also persists via saveAgentToBackend().
  const updateAgents = (next: AgentProfile[]) => {
    setAgents(next);
  };

  const saveAgentToBackend = async (profile: AgentProfile) => {
    try {
      await commandBus.upsertAgentProfileViaProtocol({
        ...profile,
        updated_at: new Date().toISOString(),
      });
    } catch (error) {
      console.warn("Failed to save agent profile to backend:", error);
    }
  };

  const deleteAgentFromBackend = async (id: string) => {
    try {
      await commandBus.deleteAgentProfileViaProtocol(id);
    } catch (error) {
      console.warn("Failed to delete agent profile from backend:", error);
    }
  };

  const setActiveProfile = async (id: string) => {
    try {
      await commandBus.setActiveAgentProfileViaProtocol(id);
      setActiveId(id);
      // Re-read to get updated default_enabled flags
      const result = await commandBus.getAgentProfilesViaProtocol();
      setAgents(result.profiles);
      setActiveId(result.active_id ?? null);
    } catch (error) {
      console.warn("Failed to set active agent profile:", error);
    }
  };

  const toggleCapabilityForSelectedProfile = (capabilityId: string) => {
    if (!selectedProfile) return;
    const allowed = selectedProfile.allowed_capabilities;
    const nextAllowed = allowed.includes(capabilityId)
      ? allowed.filter((id) => id !== capabilityId)
      : [...allowed, capabilityId];
    const next = { ...selectedProfile, allowed_capabilities: nextAllowed };
    const nextAgents = agents.map((a) => (a.id === selectedProfile.id ? next : a));
    updateAgents(nextAgents);
    saveAgentToBackend(next);
  };

  const updateMcpEndpoints = (next: McpEndpoint[]) => {
    setMcpEndpoints(next);
    saveJson("elaina_mcp_endpoints", next);
  };

  const categorized = groupCapabilitiesByCategory(capabilities);
  const nonPluginCaps = capabilities.filter((c) => !pluginSourceFor(c));

  return (
    <div className="flex flex-col gap-4 text-sm">
      {/* ── Capability Console ──────────────────────────────────────── */}
      <section className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 p-3">
        <div className="flex items-center justify-between mb-3">
          <div>
            <div className="text-[var(--elaina-text-main)] font-bold">能力目录</div>
            <div className="text-[11px] text-[var(--elaina-text-muted)]">
              已注册 {nonPluginCaps.length} 个核心能力，{pluginCapabilities.length} 个插件能力。
              选择 Agent Profile 后可以切换每个能力的开关。
            </div>
          </div>
          {agents.length > 0 && (
            <select
              value={selectedProfileId}
              onChange={(e) => setSelectedProfileId(e.target.value)}
              className="px-2 py-1.5 rounded bg-black/25 border border-[var(--elaina-border-glass)] text-white text-xs"
            >
              {agents.map((a) => (
                <option key={a.id} value={a.id}>{a.label}</option>
              ))}
            </select>
          )}
        </div>

        <div className="grid gap-3">
          {Array.from(categorized.entries()).map(([catKey, caps]) => {
            const catInfo = UI_CATEGORIES[catKey] ?? { label: catKey, icon: "📋" };
            return (
              <div key={catKey} className="rounded-lg border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/60 overflow-hidden">
                <div className="px-3 py-2 border-b border-[var(--elaina-border-glass)] flex items-center gap-2">
                  <span>{catInfo.icon}</span>
                  <span className="font-bold text-xs text-zinc-200">{catInfo.label}</span>
                  <span className="text-[10px] text-zinc-500">({caps.length})</span>
                </div>
                <div className="divide-y divide-white/5">
                  {caps.map((cap) => {
                    const checked = selectedProfile
                      ? selectedProfile.allowed_capabilities.includes(cap.id)
                      : false;
                    const isPlugin = !!pluginSourceFor(cap);
                    return (
                      <div key={cap.id} className="grid grid-cols-[auto_1fr_auto] gap-3 items-center px-3 py-2 hover:bg-white/[0.02]">
                        {/* Toggle checkbox (only for non-plugin capabilities on selected profile) */}
                        {selectedProfile && !isPlugin ? (
                          <input
                            type="checkbox"
                            checked={checked}
                            onChange={() => toggleCapabilityForSelectedProfile(cap.id)}
                            className="w-3.5 h-3.5 accent-purple-500"
                            title={checked ? "禁用此能力" : "启用此能力"}
                          />
                        ) : (
                          <span className="w-3.5" />
                        )}

                        <div className="min-w-0 flex flex-col gap-0.5">
                          <div className="flex items-center gap-1.5 flex-wrap">
                            <span className="font-mono text-[11px] text-zinc-200 truncate">{cap.id}</span>
                            {sensitivityBadge(cap.extra?.sensitivity)}
                            {agentUsableBadge(!!cap.extra?.agent_usable)}
                            {grantBadge(!!cap.extra?.requires_grant)}
                            {execModelBadge(cap.extra?.execution_model)}
                          </div>
                          <div className="text-[10px] text-zinc-500 truncate">{cap.description || cap.name}</div>
                        </div>

                        {/* Plugin source indicator */}
                        {isPlugin && (
                          <span className="px-1.5 py-0.5 rounded bg-purple-500/15 border border-purple-500/20 text-purple-200 text-[9px] font-mono">
                            {pluginSourceFor(cap)}
                          </span>
                        )}
                      </div>
                    );
                  })}
                </div>
              </div>
            );
          })}
        </div>
      </section>

      {/* ── Elaina 观测镜 ────────────────────────────────────────────── */}
      <section className="rounded-xl border border-amber-300/20 bg-amber-400/10 p-3">
        <div className="flex items-center justify-between gap-3 mb-3">
          <div>
            <div className="text-[var(--elaina-text-main)] font-bold">Elaina 观测镜</div>
            <div className="text-[11px] text-[var(--elaina-text-main)]/80">
              使用独立 WebView profile 打开网页，和你的主浏览器数据隔离。
            </div>
          </div>
          <span className="rounded-full border border-amber-200/25 bg-black/20 px-2 py-1 text-[10px] font-bold text-amber-100">
            Browser Service
          </span>
        </div>
        <div className="grid grid-cols-[1fr_auto_auto_auto] gap-2">
          <input
            value={browserUrl}
            onChange={(event) => setBrowserUrl(event.target.value)}
            className="min-w-0 px-3 py-2 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] text-white"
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

      {/* ── Agent 编排 ───────────────────────────────────────────────── */}
      <section className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 p-3">
        <div className="flex items-center justify-between gap-3 mb-3">
          <div>
            <div className="text-[var(--elaina-text-main)] font-bold">Agent 编排</div>
            <div className="text-[11px] text-[var(--elaina-text-muted)]">
              统一管理 Agent 名称、模型路由和允许调用的能力。{agentsLoaded ? "✓ 已同步后端" : "⏳ 加载中…"}
            </div>
          </div>
          <button
            onClick={() => {
              const now = new Date().toISOString();
              const profile: AgentProfile = {
                id: `agent.custom.${Date.now()}`,
                label: "自定义 Agent",
                principal: `agent.custom.${Date.now()}`,
                model_route: "reason_primary",
                allowed_capabilities: [],
                default_enabled: false, // Step 4: new profiles are NOT active by default
                created_at: now,
                updated_at: now,
              };
              const next = [...agents, profile];
              updateAgents(next);
              saveAgentToBackend(profile);
            }}
            className="px-3 py-1.5 rounded-lg bg-purple-600/90 hover:bg-purple-500 text-white text-xs font-bold"
          >
            添加 Agent
          </button>
        </div>
        <div className="grid gap-2">
          {agents.map((agent, index) => {
            const isActive = agent.id === activeId;
            return (
            <div key={agent.id} className={`grid grid-cols-[1fr_auto_1.5fr_auto] gap-2 items-center rounded-lg p-2 ${isActive ? "bg-purple-900/30 border border-purple-400/30" : "bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)]"}`}>
              <div className="flex items-center gap-1.5 min-w-0">
                {isActive && (
                  <span className="shrink-0 text-xs" title="当前活跃 Agent">⭐</span>
                )}
                <input
                  value={agent.label}
                  onChange={(event) => {
                    const next = agents.slice();
                    next[index] = { ...agent, label: event.target.value };
                    updateAgents(next);
                  }}
                  onBlur={() => saveAgentToBackend(agents[index])}
                  className="min-w-0 px-2 py-1.5 rounded bg-black/25 border border-[var(--elaina-border-glass)] text-white flex-1"
                />
              </div>
              <select
                value={agent.model_route}
                onChange={(event) => {
                  const next = agents.slice();
                  next[index] = { ...agent, model_route: event.target.value };
                  updateAgents(next);
                  saveAgentToBackend({ ...agent, model_route: event.target.value, updated_at: new Date().toISOString() });
                }}
                className="min-w-0 px-2 py-1.5 rounded bg-black/25 border border-[var(--elaina-border-glass)] text-white"
              >
                <option value="reason_primary">主思考</option>
                <option value="reason_backup">备份思考</option>
                <option value="vision_primary">视觉</option>
              </select>
              <input
                value={agent.allowed_capabilities.join(", ")}
                onChange={(event) => {
                  const next = agents.slice();
                  next[index] = {
                    ...agent,
                    allowed_capabilities: event.target.value.split(",").map((item) => item.trim()).filter(Boolean),
                  };
                  updateAgents(next);
                }}
                onBlur={() => saveAgentToBackend(agents[index])}
                className="min-w-0 px-2 py-1.5 rounded bg-black/25 border border-[var(--elaina-border-glass)] text-white font-mono text-xs"
                placeholder="capability.world_book_search, capability..."
              />
              <div className="flex items-center gap-1">
                {!isActive && (
                  <button
                    onClick={() => setActiveProfile(agent.id)}
                    className="px-2 py-1.5 rounded bg-purple-600/80 hover:bg-purple-500 text-white text-[10px] font-bold whitespace-nowrap"
                    title="设为活跃 — 对话将使用此 Profile"
                  >
                    激活
                  </button>
                )}
                <button
                  onClick={() => {
                    const removed = agents.filter((_, itemIndex) => itemIndex !== index);
                    updateAgents(removed);
                    deleteAgentFromBackend(agent.id);
                  }}
                  className="px-2 py-1.5 rounded bg-red-600/80 hover:bg-red-500 text-white text-xs font-bold"
                >
                  删除
                </button>
              </div>
            </div>
          )})}
        </div>
      </section>

      {/* ── MCP 能力入口 ─────────────────────────────────────────────── */}
      <section className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 p-3 opacity-60">
        <div className="flex items-center justify-between gap-3 mb-3">
          <div>
            <div className="text-[var(--elaina-text-main)] font-bold">MCP 能力入口</div>
            <div className="text-[11px] text-[var(--elaina-text-muted)]">
              先登记本地 MCP 连接配置，后续由 runtime adapter 接管启动与授权。（后端适配器尚未就绪，暂不可用）
            </div>
          </div>
          <button
            disabled
            onClick={() => updateMcpEndpoints([...mcpEndpoints, {
              id: `mcp.custom.${mcpEndpoints.length + 1}`,
              label: "自定义 MCP",
              command: "",
              enabled: false,
            }])}
            className="px-3 py-1.5 rounded-lg bg-cyan-600/90 hover:bg-cyan-500 text-white text-xs font-bold opacity-50 cursor-not-allowed"
          >
            添加 MCP
          </button>
        </div>
        <div className="grid gap-2">
          {mcpEndpoints.length === 0 && (
            <div className="rounded-lg border border-dashed border-[var(--elaina-border-glass)] px-3 py-4 text-center text-xs text-[var(--elaina-text-muted)]">
              还没有登记 MCP 入口。
            </div>
          )}
          {mcpEndpoints.map((endpoint, _index) => (
            <div key={endpoint.id} className="grid grid-cols-[auto_1fr_auto_auto] gap-2 items-center rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] p-2">
              <input
                value={endpoint.label}
                disabled
                className="min-w-0 px-2 py-1.5 rounded bg-black/25 border border-[var(--elaina-border-glass)] text-white opacity-50"
              />
              <input
                value={endpoint.command}
                disabled
                className="min-w-0 px-2 py-1.5 rounded bg-black/25 border border-[var(--elaina-border-glass)] text-white font-mono text-xs opacity-50"
              />
              <span className="text-xs text-zinc-500">暂不可用</span>
              <span />
            </div>
          ))}
        </div>
      </section>

      {/* ── 第三方插件与能力 ─────────────────────────────────────────── */}
      <section className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 p-3">
        <div className="flex items-center justify-between mb-3">
          <div>
            <div className="text-[var(--elaina-text-main)] font-bold">第三方插件与能力</div>
            <div className="text-[11px] text-[var(--elaina-text-muted)]">
              已加载 {providerCount} 个 provider，{pluginCapabilities.length} 个插件能力。授权会写入安全账本。
            </div>
          </div>
        </div>
        <div className="grid gap-2">
          {pluginCapabilities.length === 0 && (
            <div className="rounded-lg border border-dashed border-[var(--elaina-border-glass)] px-3 py-4 text-center text-xs text-[var(--elaina-text-muted)]">
              暂无 runtime 插件能力。将 manifest 放入 Plugins 目录并声明 runtime_impl 后会出现在这里。
            </div>
          )}
          {pluginCapabilities.map((capability) => {
            const source = pluginSourceFor(capability);
            const grant = grants.find((item) => item.source === source && item.target === capability.id && item.allowed);
            return (
              <div key={`${source}:${capability.id}`} className="flex items-center justify-between gap-3 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] p-2">
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <span className="font-mono text-xs text-purple-200 truncate">{capability.id}</span>
                    <span className="px-1.5 py-0.5 rounded bg-purple-500/20 text-purple-100 text-[10px]">{source}</span>
                  </div>
                  <div className="text-[11px] text-[var(--elaina-text-muted)] truncate">{capability.description || capability.name}</div>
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
