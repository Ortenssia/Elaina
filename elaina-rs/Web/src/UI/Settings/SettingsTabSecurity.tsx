import React from "react";
import type { CapabilityDescriptor, SecurityAuditEntry, SecurityGrant } from "../../Service/commandBus";
import type { SettingsTab } from "../../Service/settingsTypes";

interface SettingsTabSecurityProps {
  settingsTab: SettingsTab;
  auditLog: SecurityAuditEntry[];
  auditCount: number;
  grantCount: number;
  grants: SecurityGrant[];
  capabilities: CapabilityDescriptor[];
  onRefresh: () => void;
  onGrant: (source: string, target: string, reason: string) => void;
  onRevoke: (source: string, target: string) => void;
}

const parseJsonText = <T,>(text: string, fallback: T): T => {
  try {
    return JSON.parse(text) as T;
  } catch {
    return fallback;
  }
};

const commandKindLabel = (kind: string) => {
  const parsed = parseJsonText<string | Record<string, string>>(kind, kind);
  if (typeof parsed === "string") return parsed;
  if ("custom" in parsed) return parsed.custom;
  return kind;
};

const isExpiredGrant = (grant: SecurityGrant) =>
  Boolean(grant.expires_at && Date.parse(grant.expires_at) <= Date.now());

const formatScope = (scope: unknown) => {
  if (!scope || (typeof scope === "object" && Object.keys(scope as object).length === 0)) {
    return "scope: all payloads";
  }
  return `scope: ${JSON.stringify(scope)}`;
};

interface PluginPermissionRequest {
  key: string;
  source: string;
  target: string;
  reason: string;
  pluginName: string;
  trusted: boolean;
}

export const SettingsTabSecurity: React.FC<SettingsTabSecurityProps> = ({
  settingsTab,
  auditLog,
  auditCount,
  grantCount,
  grants,
  capabilities,
  onRefresh,
  onGrant,
  onRevoke,
}) => {
  if (settingsTab !== "security") {
    return null;
  }

  const denied = auditLog.filter((entry) => !entry.allowed).length;
  const pluginCapabilities = capabilities.filter((capability) => capability.extra?.plugin);
  const pluginRequests = Array.from(
    pluginCapabilities
      .reduce((requests, capability) => {
        const plugin = capability.extra?.plugin ?? {};
        const source = plugin.source_id ?? (plugin.id ? `plugin.${plugin.id}` : "");
        const permissions = Array.isArray(plugin.permissions) ? plugin.permissions : [];
        for (const permission of permissions) {
          const target = permission?.capability;
          if (!source || !target) continue;
          const key = `${source}::${target}`;
          if (!requests.has(key)) {
            requests.set(key, {
              key,
              source,
              target,
              reason: permission?.reason || "未声明用途",
              pluginName: plugin.id ?? source,
              trusted: Boolean(plugin.trusted),
            });
          }
        }
        return requests;
      }, new Map<string, PluginPermissionRequest>())
      .values(),
  );
  const activeGrant = (source: string, target: string) =>
    grants.find(
      (grant) =>
        grant.source === source &&
        grant.target === target &&
        grant.allowed &&
        !isExpiredGrant(grant),
    );

  return (
    <div className="flex flex-col gap-3 text-xs text-[var(--elaina-text-main)]">
      <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
        <div className="bg-[var(--elaina-bg-deep)]/45 border border-[var(--elaina-border-glass)] rounded-xl p-3 text-[var(--elaina-text-main)] flex flex-col justify-between">
          <div className="text-[10px] text-[var(--elaina-text-muted)] font-bold mb-1">审计总数</div>
          <div className="text-lg font-bold">{auditCount}</div>
        </div>
        <div className="bg-[var(--elaina-bg-deep)]/45 border border-[var(--elaina-border-glass)] rounded-xl p-3 text-[var(--elaina-text-main)] flex flex-col justify-between">
          <div className="text-[10px] text-[var(--elaina-text-muted)] font-bold mb-1">最近允许</div>
          <div className="text-lg font-bold text-emerald-400 drop-shadow-[0_0_6px_rgba(52,211,153,0.3)]">{auditLog.length - denied}</div>
        </div>
        <div className="bg-[var(--elaina-bg-deep)]/45 border border-[var(--elaina-border-glass)] rounded-xl p-3 text-[var(--elaina-text-main)] flex flex-col justify-between">
          <div className="text-[10px] text-[var(--elaina-text-muted)] font-bold mb-1">最近拦截</div>
          <div className="text-lg font-bold text-rose-400 drop-shadow-[0_0_6px_rgba(244,63,94,0.3)]">{denied}</div>
        </div>
        <div className="bg-[var(--elaina-bg-deep)]/45 border border-[var(--elaina-border-glass)] rounded-xl p-3 text-[var(--elaina-text-main)] flex flex-col justify-between">
          <div className="text-[10px] text-[var(--elaina-text-muted)] font-bold mb-1">授权记录</div>
          <div className="text-lg font-bold text-sky-400 drop-shadow-[0_0_6px_rgba(56,189,248,0.3)]">{grantCount}</div>
        </div>
      </div>

      {/* Explanation Banner to answer user's question about read-only audit log */}
      <div className="rounded-xl border border-purple-500/20 bg-purple-950/20 p-3.5 leading-relaxed text-[11px] text-zinc-300 flex flex-col gap-1.5 shadow-[inset_0_0_12px_rgba(168,85,247,0.05)]">
        <div className="font-bold text-xs text-[var(--elaina-gold)] flex items-center gap-1.5">
          <span>🛡️</span>
          <span>安全审计账本说明 / Security Audit Ledger Guide</span>
        </div>
        <div className="flex flex-col gap-1.5 text-zinc-400">
          <p>
            <strong className="text-zinc-200">1. 为什么审计记录无法开关？</strong><br />
            此列表为「历史审计账本」（只读操作日志），记录 Elaina 运行时核心 API 及内部调用的调用记录以供安全追溯。由于是历史发生的事实记录，因此不可篡改或关闭。
          </p>
          <p>
            <strong className="text-zinc-200">2. 如何管理主动授权开关？</strong><br />
            如需配置 Agent 的核心能力权限，请前往左侧的 <strong className="text-[var(--elaina-gold)]">「扩展能力」</strong> 章节，选择相应的 Agent Profile 进行启用或禁用配置。
          </p>
          <p>
            <strong className="text-zinc-200">3. 第三方插件权限控制</strong><br />
            当加载了第三方插件并请求能力时，下方会自动呈现 <strong className="text-sky-300">「插件授权管理」</strong> 卡片，届时您可以通过其右侧的 <strong className="text-sky-300">GRANT / REVOKE</strong> 按钮动态开启或撤销对该插件的授权。
          </p>
        </div>
      </div>

      <button
        onClick={onRefresh}
        className="self-start px-4 py-2 rounded-xl bg-[var(--elaina-primary)]/85 hover:bg-[var(--elaina-primary)] border border-[var(--elaina-primary-light)]/20 text-white font-bold transition-all shadow-[0_2px_8px_rgba(124,92,191,0.25)]"
      >
        🔄 刷新审计账本
      </button>

      {pluginCapabilities.length > 0 && (
        <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-3.5">
          <div className="font-bold text-[11px] text-[var(--elaina-gold)] mb-3">🛡️ 插件权限声明</div>
          <div className="grid gap-2.5">
            {pluginCapabilities.map((capability) => {
              const plugin = capability.extra?.plugin ?? {};
              const permission = capability.extra?.permission;
              return (
                <div
                  key={capability.id}
                  className="grid grid-cols-[1fr_auto] gap-3 rounded-lg border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/25 p-2.5 hover:bg-[var(--elaina-bg-surface)]/45 transition-all"
                >
                  <div className="min-w-0 flex flex-col gap-0.5">
                    <div className="font-bold text-[11px] text-[var(--elaina-text-main)] truncate">
                      {plugin.source_id ?? plugin.id ?? "plugin"} · {capability.name}
                    </div>
                    <div className="text-[10px] text-[var(--elaina-text-muted)] opacity-60 font-mono truncate">{capability.id}</div>
                    <div className="text-[10px] text-[var(--elaina-text-muted)] mt-1">
                      {permission?.reason || "未声明用途"}
                    </div>
                  </div>
                  <span
                    className={`self-start px-2 py-0.5 rounded-full text-[9px] font-bold tracking-wider ${
                      permission
                        ? "bg-emerald-950/45 border border-emerald-500/30 text-emerald-300"
                        : "bg-amber-950/45 border border-amber-500/30 text-amber-300"
                    }`}
                  >
                    {permission ? "DECLARED" : "MISSING"}
                  </span>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {pluginRequests.length > 0 && (
        <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-3.5">
          <div className="font-bold text-[11px] text-[var(--elaina-gold)] mb-3">🔑 插件授权管理</div>
          <div className="grid gap-2.5">
            {pluginRequests.map((request) => {
              const grant = activeGrant(request.source, request.target);
              return (
                <div
                  key={request.key}
                  className="grid grid-cols-[1fr_auto] gap-3 rounded-lg border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/25 p-2.5 hover:bg-[var(--elaina-bg-surface)]/45 transition-all"
                >
                  <div className="min-w-0 flex flex-col gap-0.5">
                    <div className="font-bold text-[11px] text-[var(--elaina-text-main)] truncate">
                      {request.source} → {request.target}
                    </div>
                    <div className="text-[10px] text-[var(--elaina-text-muted)] opacity-80 truncate">
                      {request.pluginName} · {request.trusted ? "trusted" : "untrusted"}
                    </div>
                    <div className="text-[10px] text-[var(--elaina-text-muted)] mt-1">{request.reason}</div>
                    {grant && (
                      <div className="mt-1.5 pt-1.5 border-t border-[var(--elaina-border-glass)] flex flex-col gap-0.5">
                        <div className="text-[10px] text-sky-400">
                          grant #{grant.id} · {grant.granted_by} · {grant.updated_at}
                        </div>
                        <div className="text-[10px] text-[var(--elaina-text-muted)] opacity-60 truncate">
                          {formatScope(grant.scope_json)}
                          {grant.expires_at ? ` · expires ${grant.expires_at}` : ""}
                        </div>
                      </div>
                    )}
                  </div>
                  <button
                    onClick={() =>
                      grant
                        ? onRevoke(request.source, request.target)
                        : onGrant(request.source, request.target, request.reason)
                    }
                    className={`self-start px-2.5 py-1 rounded-lg text-[10px] font-bold transition-all border ${
                      grant
                        ? "bg-rose-950/45 border-rose-500/30 text-rose-300 hover:bg-rose-900/50"
                        : "bg-sky-950/45 border-sky-500/30 text-sky-300 hover:bg-sky-900/50"
                    }`}
                  >
                    {grant ? "REVOKE" : "GRANT"}
                  </button>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {grants.length > 0 && (
        <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-3.5">
          <div className="font-bold text-[11px] text-[var(--elaina-gold)] mb-3">📜 授权账本</div>
          <div className="grid gap-2.5">
            {grants.slice(0, 8).map((grant) => {
              const expired = isExpiredGrant(grant);
              return (
                <div
                  key={grant.id}
                  className="grid grid-cols-[1fr_auto] gap-3 rounded-lg border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/25 p-2.5 hover:bg-[var(--elaina-bg-surface)]/45 transition-all"
                >
                  <div className="min-w-0 flex flex-col gap-0.5">
                    <div className="font-bold text-[11px] text-[var(--elaina-text-main)] truncate">
                      {grant.source} → {grant.target}
                    </div>
                    <div className="text-[10px] text-[var(--elaina-text-muted)] truncate">
                      {formatScope(grant.scope_json)}
                    </div>
                    <div className="text-[10px] text-[var(--elaina-text-muted)] opacity-60">
                      {grant.expires_at ? `expires ${grant.expires_at}` : "no expiry"} ·{" "}
                      {grant.updated_at}
                    </div>
                  </div>
                  <span
                    className={`self-start px-2 py-0.5 rounded-full text-[9px] font-bold tracking-wider border ${
                      grant.allowed && !expired
                        ? "bg-sky-950/45 border-sky-500/30 text-sky-300"
                        : "bg-zinc-950/40 border border-zinc-700/30 text-[var(--elaina-text-muted)]"
                    }`}
                  >
                    {grant.allowed && !expired ? "ACTIVE" : expired ? "EXPIRED" : "REVOKED"}
                  </span>
                </div>
              );
            })}
          </div>
        </div>
      )}

      <div className="flex flex-col gap-2.5 max-h-[360px] overflow-y-auto pr-0.5 scrollbar-thin scrollbar-thumb-[var(--elaina-primary)]">
        {auditLog.map((entry) => {
          const allowedSources = parseJsonText<string[]>(entry.allowed_sources, []);
          return (
            <div
              key={entry.id}
              className="bg-[var(--elaina-bg-deep)]/30 border border-[var(--elaina-border-glass)] rounded-lg p-2.5 text-[var(--elaina-text-main)] grid gap-2"
            >
              <div className="flex items-center justify-between gap-3">
                <span className="font-bold text-[11px] truncate">
                  {entry.source} → {entry.target}
                </span>
                <span
                  className={`px-2 py-0.5 rounded-full text-[9px] font-bold tracking-wider border ${
                    entry.allowed
                      ? "bg-emerald-950/45 border border-emerald-500/30 text-emerald-400"
                      : "bg-rose-950/45 border border-rose-500/30 text-rose-400"
                  }`}
                >
                  {entry.allowed ? "ALLOW" : "DENY"}
                </span>
              </div>
              <div className="text-[10px] text-[var(--elaina-text-muted)] opacity-60 font-mono">
                {entry.timestamp} · {commandKindLabel(entry.kind)} · {entry.command_id}
              </div>
              <div className="text-[11px] text-[var(--elaina-text-muted)] leading-relaxed">{entry.reason}</div>
              {allowedSources.length > 0 && (
                <div className="flex flex-wrap gap-1.5 pt-1">
                  {allowedSources.map((source) => (
                    <span
                      key={source}
                      className="px-1.5 py-0.5 rounded bg-[var(--elaina-bg-deep)] border border-[var(--elaina-border-glass)] text-[9px] text-[var(--elaina-text-muted)]"
                    >
                      {source}
                    </span>
                  ))}
                </div>
              )}
            </div>
          );
        })}
        {auditLog.length === 0 && (
          <div className="bg-[var(--elaina-bg-deep)]/30 border border-[var(--elaina-border-glass)] rounded-xl p-5 text-[var(--elaina-text-muted)] italic text-center">
            暂无安全审计记录。
          </div>
        )}
      </div>
    </div>
  );
};
