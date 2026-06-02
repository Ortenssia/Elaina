// ── Social Accounts Settings Tab ────────────────────────────────────────
// OS Console panel for managing Elaina's social account connectors.
// Shows connector status, inbound inbox, outbound drafts with
// approve/reject controls, and audit trail.

import type { SettingsTab } from "../../Service/settingsTypes";
import { commandBus } from "../../Service/commandBus";
import { useState, useEffect } from "react";

// ── DTO types (mirrors Rust interface/social_account.rs) ───────────────

interface ConnectorStatus {
  connector_id: string;
  platform: string;
  running: boolean;
  enabled: boolean;
  last_connected_at?: string;
  last_event_at?: string;
  events_received: number;
  commands_dispatched: number;
  outbound_sent: number;
  error?: string;
}

interface SocialInboundEvent {
  schema_version: number;
  event_id: string;
  platform: string;
  connector_id: string;
  account_id: string;
  conversation_id: string;
  conversation_type: string;
  sender_id: string;
  sender_display: string;
  text: string;
  received_at: string;
  risk: {
    external_visibility: string;
    trusted_sender: boolean;
    mentions_elaina: boolean;
  };
}

interface SocialOutboundDraft {
  draft_id: string;
  platform: string;
  connector_id: string;
  conversation_id: string;
  reply_to_event_id?: string;
  text: string;
  visibility: string;
  requires_approval: boolean;
  approval_kind?: string;
  expires_at?: string;
  audit: { reason: string; policy: string };
  status: string;
}

interface SocialAuditEntry {
  audit_id: string;
  connector_id: string;
  platform: string;
  action: string;
  conversation_id?: string;
  sender_id?: string;
  reference_id?: string;
  created_at: string;
  reason: string;
}

interface SocialAccountsSnapshot {
  accounts: ConnectorStatus[];
}

// ── Component ───────────────────────────────────────────────────────────

interface Props {
  settingsTab: SettingsTab;
  onRefresh: () => void;
}

export function SettingsTabSocialAccounts({ settingsTab, onRefresh }: Props) {
  const [accounts, setAccounts] = useState<ConnectorStatus[]>([]);
  const [inbox, setInbox] = useState<SocialInboundEvent[]>([]);
  const [drafts, setDrafts] = useState<SocialOutboundDraft[]>([]);
  const [auditLog, setAuditLog] = useState<SocialAuditEntry[]>([]);
  const [selectedConnector, setSelectedConnector] = useState<string>("");
  const [loading, setLoading] = useState(false);

  // Load accounts list on mount
  useEffect(() => {
    if (settingsTab !== "social") return;
    loadAccounts();
  }, [settingsTab]);

  // When a connector is selected, load its details
  useEffect(() => {
    if (!selectedConnector) return;
    loadConnectorDetails(selectedConnector);
  }, [selectedConnector]);

  async function loadAccounts() {
    setLoading(true);
    try {
      const result = await commandBus.listSocialAccounts();
      setAccounts((result.accounts || []) as ConnectorStatus[]);
      if (result.accounts?.length > 0 && !selectedConnector) {
        setSelectedConnector((result.accounts[0] as ConnectorStatus).connector_id);
      }
    } catch (err) {
      console.warn("[social-accounts] Failed to load accounts:", err);
    } finally {
      setLoading(false);
    }
  }

  async function loadConnectorDetails(connectorId: string) {
    const [inboxResult, draftsResult, auditResult] = await Promise.allSettled([
      commandBus.getSocialAccountInbox(connectorId),
      commandBus.getSocialAccountDrafts(connectorId),
      commandBus.getSocialAccountAudit(connectorId),
    ]);

    if (inboxResult.status === "fulfilled") {
      setInbox((inboxResult.value || []) as SocialInboundEvent[]);
    } else {
      console.warn("[social-accounts] Failed to load inbox:", inboxResult.reason);
    }
    if (draftsResult.status === "fulfilled") {
      setDrafts((draftsResult.value || []) as SocialOutboundDraft[]);
    } else {
      console.warn("[social-accounts] Failed to load drafts:", draftsResult.reason);
    }
    if (auditResult.status === "fulfilled") {
      setAuditLog((auditResult.value || []) as SocialAuditEntry[]);
    } else {
      console.warn("[social-accounts] Failed to load audit:", auditResult.reason);
    }
  }

  async function approveDraft(draftId: string) {
    try {
      await commandBus.approveSocialDraft(draftId);
      loadConnectorDetails(selectedConnector);
    } catch (err) {
      console.error("[social-accounts] Failed to approve draft:", err);
    }
  }

  async function rejectDraft(draftId: string) {
    try {
      await commandBus.rejectSocialDraft(draftId, "Rejected from OS Console");
      loadConnectorDetails(selectedConnector);
    } catch (err) {
      console.error("[social-accounts] Failed to reject draft:", err);
    }
  }

  async function purgeInbox() {
    if (!selectedConnector) return;
    try {
      await commandBus.purgeSocialInbox(selectedConnector);
      loadConnectorDetails(selectedConnector);
    } catch (err) {
      console.error("[social-accounts] Failed to purge inbox:", err);
    }
  }

  if (settingsTab !== "social") return null;

  const selectedAccount = accounts.find((a) => a.connector_id === selectedConnector);
  const pendingDrafts = drafts.filter((d) => d.status === "pending");
  const recentAudit = auditLog.slice(0, 20);

  return (
    <div className="flex flex-col gap-4 text-xs text-[var(--elaina-text-main)]">
      {/* Header */}
      <div className="relative overflow-hidden rounded-3xl border border-[var(--elaina-border-glass)] bg-[radial-gradient(circle_at_12%_10%,rgba(98,180,240,0.18),transparent_28%),linear-gradient(135deg,rgba(9,13,24,0.92),rgba(22,32,49,0.82))] p-5 shadow-[0_18px_50px_rgba(0,0,0,0.38)]">
        <div className="absolute right-0 top-0 h-28 w-28 rounded-full bg-sky-400/20 blur-3xl" />
        <div className="relative flex flex-wrap items-start justify-between gap-3">
          <div>
            <div className="text-[10px] uppercase tracking-[0.28em] text-[var(--elaina-text-muted)]">
              Social Account Agent
            </div>
            <h4 className="mt-1 text-2xl font-black text-sky-300 drop-shadow-[0_0_10px_rgba(98,180,240,0.3)]">
              社交账号控制台
            </h4>
            <p className="mt-2 max-w-[620px] text-[11px] leading-relaxed text-[var(--elaina-text-muted)]">
              管理 Elaina 的社交平台连接器。查看收发消息、审批待发回复、审计操作记录。
              所有对外操作均经过策略审批，密钥永不落盘。
            </p>
          </div>
          <button
            onClick={() => { onRefresh(); loadAccounts(); }}
            className="rounded-xl border border-sky-400/30 bg-sky-400/15 px-4 py-2 text-[11px] font-black tracking-wider text-sky-300 shadow-[0_0_18px_rgba(98,180,240,0.12)] transition-all hover:bg-sky-400/25 cursor-pointer"
          >
            刷新控制台
          </button>
        </div>

        {/* Connector list */}
        <div className="relative mt-5 flex flex-wrap gap-2">
          {accounts.map((account) => (
            <button
              key={account.connector_id}
              onClick={() => setSelectedConnector(account.connector_id)}
              className={`rounded-xl border px-3 py-2 text-left transition-all cursor-pointer ${
                selectedConnector === account.connector_id
                  ? "border-sky-400/50 bg-sky-400/15 text-sky-200 shadow-[0_0_18px_rgba(98,180,240,0.12)]"
                  : "border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 hover:bg-white/5"
              }`}
            >
              <div className="text-sm font-black">{account.platform.toUpperCase()}</div>
              <div className="text-[10px] text-[var(--elaina-text-muted)]">
                {account.connector_id}
              </div>
              <div className="mt-1 flex items-center gap-1.5">
                <span className={`h-1.5 w-1.5 rounded-full ${
                  account.running && account.enabled ? "bg-emerald-400" : "bg-rose-400"
                }`} />
                <span className="text-[9px]">
                  {account.running ? "Running" : "Stopped"}
                  {!account.enabled && " (Disabled)"}
                </span>
              </div>
            </button>
          ))}
          {accounts.length === 0 && (
            <div className="rounded-xl border border-dashed border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 p-3 text-center text-[var(--elaina-text-muted)] w-full">
              暂无配置的连接器。启动社交连接器 sidecar 后将在此显示。
            </div>
          )}
        </div>
      </div>

      {selectedAccount && (
        <div className="grid gap-4 xl:grid-cols-[1fr_1fr]">
          {/* Status panel */}
          <section className="rounded-3xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-4 shadow-[0_12px_32px_rgba(0,0,0,0.22)]">
            <div className="mb-3 text-[11px] font-black uppercase tracking-[0.22em] text-sky-300">
              连接器状态
            </div>
            <div className="grid grid-cols-2 gap-2 md:grid-cols-4">
              <MiniStat label="Platform" value={selectedAccount.platform} />
              <MiniStat label="Running" value={selectedAccount.running ? "Yes" : "No"} />
              <MiniStat label="Enabled" value={selectedAccount.enabled ? "Yes" : "No"} />
              <MiniStat label="Error" value={selectedAccount.error || "None"} />
            </div>
            <div className="mt-2 grid grid-cols-3 gap-2">
              <MiniStat label="Events Received" value={`${selectedAccount.events_received}`} />
              <MiniStat label="Commands Sent" value={`${selectedAccount.commands_dispatched}`} />
              <MiniStat label="Outbound Sent" value={`${selectedAccount.outbound_sent}`} />
            </div>
            <div className="mt-2 grid grid-cols-2 gap-2">
              <MiniStat label="Last Connected" value={selectedAccount.last_connected_at?.split("T")[0] || "Never"} />
              <MiniStat label="Last Event" value={selectedAccount.last_event_at?.split("T")[0] || "Never"} />
            </div>
          </section>

          {/* Inbox panel */}
          <section className="rounded-3xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-4 shadow-[0_12px_32px_rgba(0,0,0,0.22)]">
            <div className="mb-3 flex items-center justify-between">
              <span className="text-[11px] font-black uppercase tracking-[0.22em] text-emerald-300">
                收件箱 ({inbox.length})
              </span>
              <button
                onClick={purgeInbox}
                className="rounded-lg border border-rose-400/25 bg-rose-400/10 px-2 py-1 text-[9px] font-bold text-rose-300 hover:bg-rose-400/20 cursor-pointer"
              >
                清空
              </button>
            </div>
            <div className="grid max-h-64 gap-2 overflow-auto">
              {inbox.slice(0, 15).map((event) => (
                <div
                  key={event.event_id}
                  className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-2"
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-bold text-[10px] truncate max-w-[160px]">
                      {event.sender_display || event.sender_id}
                    </span>
                    <span className="font-mono text-[9px] text-[var(--elaina-text-muted)]">
                      {event.conversation_type}
                    </span>
                  </div>
                  <div className="mt-1 text-[10px] leading-relaxed text-[var(--elaina-text-muted)] truncate">
                    {event.text.substring(0, 100)}
                  </div>
                  <div className="mt-1 flex items-center gap-2">
                    {event.risk.mentions_elaina && (
                      <span className="rounded-full border border-amber-400/30 bg-amber-400/10 px-1.5 py-0.5 text-[8px] font-black text-amber-300">
                        @mentioned
                      </span>
                    )}
                    {event.risk.trusted_sender && (
                      <span className="rounded-full border border-emerald-400/30 bg-emerald-400/10 px-1.5 py-0.5 text-[8px] font-black text-emerald-300">
                        trusted
                      </span>
                    )}
                  </div>
                </div>
              ))}
              {inbox.length === 0 && (
                <div className="rounded-xl border border-dashed border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 p-3 text-center text-[var(--elaina-text-muted)]">
                  暂无收件记录
                </div>
              )}
            </div>
          </section>

          {/* Drafts (approval cards) */}
          <section className="rounded-3xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-4 shadow-[0_12px_32px_rgba(0,0,0,0.22)] xl:col-span-2">
            <div className="mb-3 flex items-center justify-between">
              <span className="text-[11px] font-black uppercase tracking-[0.22em] text-amber-300">
                待审批草稿 ({pendingDrafts.length})
              </span>
              <span className="text-[9px] text-[var(--elaina-text-muted)]">
                共 {drafts.length} 条草稿
              </span>
            </div>
            <div className="grid gap-2 max-h-80 overflow-auto">
              {drafts.map((draft) => {
                const isPending = draft.status === "pending";
                const toneClass = {
                  pending: "border-amber-400/30 bg-amber-400/5",
                  approved: "border-emerald-400/20 bg-emerald-400/5",
                  rejected: "border-rose-400/20 bg-rose-400/5",
                  sent: "border-sky-400/20 bg-sky-400/5",
                  expired: "border-zinc-400/20 bg-zinc-400/5",
                  cancelled: "border-zinc-400/20 bg-zinc-400/5",
                }[draft.status] || "";

                return (
                  <div
                    key={draft.draft_id}
                    className={`rounded-xl border p-3 ${toneClass} bg-[var(--elaina-bg-surface)]/15`}
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex items-center gap-2 min-w-0">
                        <span className="font-black text-[10px] truncate">
                          {draft.conversation_id}
                        </span>
                        <span className={`rounded-full border px-1.5 py-0.5 text-[8px] font-black ${
                          isPending ? "border-amber-400/40 text-amber-300" : "border-zinc-400/40 text-zinc-400"
                        }`}>
                          {draft.status.toUpperCase()}
                        </span>
                        <span className="text-[9px] text-[var(--elaina-text-muted)]">
                          {draft.visibility}
                        </span>
                      </div>
                      <div className="flex items-center gap-1.5">
                        {isPending && (
                          <>
                            <button
                              onClick={() => approveDraft(draft.draft_id)}
                              className="rounded-lg border border-emerald-400/30 bg-emerald-400/15 px-2 py-1 text-[9px] font-bold text-emerald-300 hover:bg-emerald-400/25 cursor-pointer"
                            >
                              批准
                            </button>
                            <button
                              onClick={() => rejectDraft(draft.draft_id)}
                              className="rounded-lg border border-rose-400/30 bg-rose-400/15 px-2 py-1 text-[9px] font-bold text-rose-300 hover:bg-rose-400/25 cursor-pointer"
                            >
                              拒绝
                            </button>
                          </>
                        )}
                      </div>
                    </div>
                    <div className="mt-1 text-[10px] leading-relaxed text-[var(--elaina-text-main)]">
                      {draft.text}
                    </div>
                    <div className="mt-1 font-mono text-[9px] text-[var(--elaina-text-muted)]">
                      {draft.audit.reason} · {draft.audit.policy}
                      {draft.expires_at && ` · expires ${new Date(draft.expires_at).toLocaleString()}`}
                    </div>
                  </div>
                );
              })}
              {drafts.length === 0 && (
                <div className="rounded-xl border border-dashed border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 p-3 text-center text-[var(--elaina-text-muted)]">
                  暂无待发草稿
                </div>
              )}
            </div>
          </section>

          {/* Audit log */}
          <section className="rounded-3xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-4 shadow-[0_12px_32px_rgba(0,0,0,0.22)] xl:col-span-2">
            <div className="mb-3 flex items-center justify-between">
              <span className="text-[11px] font-black uppercase tracking-[0.22em] text-zinc-300">
                审计日志 ({auditLog.length})
              </span>
            </div>
            <div className="grid max-h-64 gap-2 overflow-auto">
              {recentAudit.map((entry) => (
                <div
                  key={entry.audit_id}
                  className="flex items-center justify-between gap-3 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/10 p-2"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="font-mono text-[9px] text-sky-300">
                        {entry.action}
                      </span>
                      <span className="font-mono text-[9px] text-[var(--elaina-text-muted)]">
                        {entry.reason.substring(0, 60)}
                      </span>
                    </div>
                    {entry.sender_id && (
                      <div className="mt-0.5 text-[9px] text-[var(--elaina-text-muted)]">
                        sender: {entry.sender_id} · conv: {entry.conversation_id || "-"}
                      </div>
                    )}
                  </div>
                  <span className="font-mono text-[9px] text-[var(--elaina-text-muted)] shrink-0">
                    {new Date(entry.created_at).toLocaleTimeString()}
                  </span>
                </div>
              ))}
              {auditLog.length === 0 && (
                <div className="rounded-xl border border-dashed border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 p-3 text-center text-[var(--elaina-text-muted)]">
                  暂无审计记录
                </div>
              )}
            </div>
          </section>
        </div>
      )}
    </div>
  );
}

// ── Helper components ───────────────────────────────────────────────────

function MiniStat({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-2">
      <div className="truncate text-[9px] font-black uppercase tracking-[0.16em] text-[var(--elaina-text-muted)]">
        {label}
      </div>
      <div className="mt-0.5 truncate text-sm font-black text-[var(--elaina-text-main)]">
        {value}
      </div>
    </div>
  );
}
