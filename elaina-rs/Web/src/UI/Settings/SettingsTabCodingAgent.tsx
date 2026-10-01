import type {
  CodingAgentArtifactsResult,
  CodingAgentDiffSummary,
  CodingAgentSession,
  CodingAgentSessionDetail,
  CodingAgentSessionList,
  CodingAgentApprovalKind,
} from "../../Service/commandBus";
import type {
  StartSessionForm,
  SendMessageForm,
  ApproveStepForm,
} from "../../Service/settings/codingAgentSettings";
import {
  Panel,
  MiniStat,
  ServiceButton,
  EmptyLine,
  PlanCardPreview,
  lifecycleTone,
  isActiveCodingStatus,
  compactPath,
  formatUnknown,
  CollapsibleLog,
  settingsInput,
} from "./SettingsComponents";
import { useState } from "react";

const APPROVAL_KIND_OPTIONS: CodingAgentApprovalKind[] = [
  "start_session", "merge_to_base", "commit", "push", "reset", "delete", "dependency_install", "dangerous_command",
];

// ── Inner form components ────────────────────────────────────────

function StartSessionFormInner({
  form, onSubmit, onCancel,
}: {
  form: StartSessionForm;
  onSubmit: (form: StartSessionForm) => void;
  onCancel: () => void;
}) {
  const [local, setLocal] = useState<StartSessionForm>(form);
  return (
    <div className="flex flex-col gap-3 text-xs">
      <label className="flex flex-col gap-1">
        <span className="font-bold text-[var(--elaina-text-muted)]">Goal</span>
        <textarea
          className={`${settingsInput} min-h-[80px] resize-y`}
          value={local.goal}
          onChange={(e) => setLocal({ ...local, goal: e.target.value })}
          placeholder="What should the agent do?"
        />
      </label>
      <label className="flex flex-col gap-1">
        <span className="font-bold text-[var(--elaina-text-muted)]">Workspace Root</span>
        <input
          className={settingsInput}
          value={local.workspaceRoot}
          onChange={(e) => setLocal({ ...local, workspaceRoot: e.target.value })}
          placeholder="Project root or absolute path"
        />
      </label>
      <label className="flex flex-col gap-1">
        <span className="font-bold text-[var(--elaina-text-muted)]">Adapter</span>
        <input
          className={settingsInput}
          value={local.adapter}
          onChange={(e) => setLocal({ ...local, adapter: e.target.value })}
          placeholder="fake"
        />
      </label>
      <div className="mt-2 flex justify-end gap-2">
        <button onClick={onCancel} className="px-4 py-1.5 rounded-lg border border-[var(--elaina-border-glass)] text-[var(--elaina-text-muted)] hover:text-white transition-colors cursor-pointer">取消</button>
        <button onClick={() => onSubmit(local)} className="px-4 py-1.5 rounded-lg bg-emerald-600/90 hover:bg-emerald-500 text-white font-bold transition-colors cursor-pointer">启动</button>
      </div>
    </div>
  );
}

function SendMessageFormInner({
  form, onSubmit, onCancel,
}: {
  form: SendMessageForm;
  onSubmit: (form: SendMessageForm) => void;
  onCancel: () => void;
}) {
  const [local, setLocal] = useState<SendMessageForm>(form);
  return (
    <div className="flex flex-col gap-3 text-xs">
      <div className="rounded-lg border border-[var(--elaina-border-glass)] bg-black/20 px-3 py-2 font-mono text-[10px] text-[var(--elaina-text-muted)]">
        {form.session.session_id} · {form.session.adapter}
      </div>
      <label className="flex flex-col gap-1">
        <span className="font-bold text-[var(--elaina-text-muted)]">消息内容</span>
        <textarea
          className={`${settingsInput} min-h-[80px] resize-y`}
          value={local.text}
          onChange={(e) => setLocal({ ...local, text: e.target.value })}
          placeholder="Type your message..."
          autoFocus
        />
      </label>
      <div className="mt-2 flex justify-end gap-2">
        <button onClick={onCancel} className="px-4 py-1.5 rounded-lg border border-[var(--elaina-border-glass)] text-[var(--elaina-text-muted)] hover:text-white transition-colors cursor-pointer">取消</button>
        <button onClick={() => onSubmit(local)} className="px-4 py-1.5 rounded-lg bg-emerald-600/90 hover:bg-emerald-500 text-white font-bold transition-colors cursor-pointer">发送</button>
      </div>
    </div>
  );
}

function ApproveStepFormInner({
  form, onSubmit, onCancel,
}: {
  form: ApproveStepForm;
  onSubmit: (form: ApproveStepForm) => void;
  onCancel: () => void;
}) {
  const [local, setLocal] = useState<ApproveStepForm>(form);
  return (
    <div className="flex flex-col gap-3 text-xs">
      <div className="rounded-lg border border-[var(--elaina-border-glass)] bg-black/20 px-3 py-2 font-mono text-[10px] text-[var(--elaina-text-muted)]">
        {form.session.session_id} · {form.session.adapter}
      </div>
      <label className="flex flex-col gap-1">
        <span className="font-bold text-[var(--elaina-text-muted)]">Approval ID</span>
        <input
          className={settingsInput}
          value={local.approvalId}
          onChange={(e) => setLocal({ ...local, approvalId: e.target.value })}
        />
      </label>
      <label className="flex flex-col gap-1">
        <span className="font-bold text-[var(--elaina-text-muted)]">Action Kind</span>
        <select
          className={settingsInput}
          value={local.actionKind}
          onChange={(e) => setLocal({ ...local, actionKind: e.target.value as CodingAgentApprovalKind })}
        >
          {APPROVAL_KIND_OPTIONS.map((k) => <option key={k} value={k}>{k}</option>)}
        </select>
      </label>
      <label className="flex flex-col gap-1">
        <span className="font-bold text-[var(--elaina-text-muted)]">Note</span>
        <textarea
          className={`${settingsInput} min-h-[60px] resize-y`}
          value={local.note}
          onChange={(e) => setLocal({ ...local, note: e.target.value })}
        />
      </label>
      <div className="mt-2 flex justify-end gap-2">
        <button onClick={onCancel} className="px-4 py-1.5 rounded-lg border border-[var(--elaina-border-glass)] text-[var(--elaina-text-muted)] hover:text-white transition-colors cursor-pointer">取消</button>
        <button
          onClick={() => onSubmit(local)}
          className={`px-4 py-1.5 rounded-lg text-white font-bold transition-colors cursor-pointer ${
            local.granted ? "bg-emerald-600/90 hover:bg-emerald-500" : "bg-red-600/90 hover:bg-red-500"
          }`}
        >
          {local.granted ? "批准" : "拒绝"}
        </button>
      </div>
    </div>
  );
}

// ── Main tab component ───────────────────────────────────────────

interface SettingsTabCodingAgentProps {
  developerMode: boolean;
  codingAgentSessions: CodingAgentSessionList | null;
  codingAgentSessionsStatus: "unavailable" | "loading" | "ready" | "error";
  codingAgentSessionsError: string;
  codingAgentSessionDetail: CodingAgentSessionDetail | null;
  codingAgentDiff: CodingAgentDiffSummary | null;
  codingAgentArtifacts: CodingAgentArtifactsResult | null;
  startSessionForm: StartSessionForm | null;
  sendMessageForm: SendMessageForm | null;
  approveStepForm: ApproveStepForm | null;
  onRefreshCodingAgentSessions: () => void;
  onInspectCodingAgentSession: (sessionId: string) => void;
  onStartCodingAgentSession: () => void;
  onCancelCodingAgentSession: (session: CodingAgentSession) => void;
  onDiscardCodingAgentSession: (session: CodingAgentSession) => void;
  onSendCodingAgentMessage: (session: CodingAgentSession) => void;
  onApproveCodingAgentStep: (session: CodingAgentSession, granted: boolean) => void;
  onSubmitStartSession: (form: StartSessionForm) => void;
  onCloseStartSessionForm: () => void;
  onSubmitSendMessage: (form: SendMessageForm) => void;
  onCloseSendMessageForm: () => void;
  onSubmitApproveStep: (form: ApproveStepForm) => void;
  onCloseApproveStepForm: () => void;
}

export const SettingsTabCodingAgent = ({
  developerMode,
  codingAgentSessions,
  codingAgentSessionDetail,
  codingAgentDiff,
  codingAgentSessionsStatus,
  codingAgentSessionsError,
  codingAgentArtifacts,
  startSessionForm,
  sendMessageForm,
  approveStepForm,
  onRefreshCodingAgentSessions,
  onInspectCodingAgentSession,
  onStartCodingAgentSession,
  onCancelCodingAgentSession,
  onDiscardCodingAgentSession,
  onSendCodingAgentMessage,
  onApproveCodingAgentStep,
  onSubmitStartSession,
  onCloseStartSessionForm,
  onSubmitSendMessage,
  onCloseSendMessageForm,
  onSubmitApproveStep,
  onCloseApproveStepForm,
}: SettingsTabCodingAgentProps) => {
  const codingSessions = codingAgentSessions?.sessions ?? [];
  const activeCodingSessions = codingSessions.filter((session) => isActiveCodingStatus(session.status)).length;
  const selectedCodingSession = codingAgentSessionDetail?.session ?? null;
  const selectedCodingSessionId = selectedCodingSession?.session_id ?? "";
  const selectedHasPendingApproval = Boolean(selectedCodingSession?.pending_approval);
  const codingDiagnostics = [
    ...(codingAgentSessions?.diagnostics ?? []),
    ...(codingAgentSessionDetail?.diagnostics ?? []),
  ].filter(Boolean);

  return (
    <div className="flex flex-col gap-4 text-xs text-[var(--elaina-text-main)]">
      <Panel title="Coding Agents">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-3">
          <div className="grid flex-1 grid-cols-2 gap-2 md:grid-cols-4">
            <MiniStat label="Enabled" value={codingAgentSessions ? (codingAgentSessions.enabled ? "yes" : "no") : "unknown"} />
            <MiniStat label="Sessions" value={codingAgentSessions ? `${codingAgentSessions.total ?? codingSessions.length}` : "unknown"} />
            <MiniStat label="Active" value={codingAgentSessions ? `${activeCodingSessions}` : "unknown"} />
            <MiniStat label="Selected" value={selectedCodingSession?.adapter ?? "none"} />
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            <ServiceButton label="Refresh" onClick={onRefreshCodingAgentSessions} />
            <ServiceButton label="Start" onClick={onStartCodingAgentSession} />
          </div>
        </div>

        {codingAgentSessionsStatus !== "ready" && <EmptyLine text={codingAgentSessionsStatus === "loading" ? "正在读取 Coding Agents 状态…" : codingAgentSessionsStatus === "error" ? `状态读取失败：${codingAgentSessionsError}` : "Coding Agents 状态尚未读取。"} />}

        <div className="grid gap-4 xl:grid-cols-[1.05fr_0.95fr]">
          <div className="grid gap-2">
            {codingSessions.slice(0, 10).map((session) => {
              const selected = selectedCodingSessionId === session.session_id;
              return (
                <div
                  key={session.session_id}
                  className={`grid gap-3 rounded-2xl border p-3 md:grid-cols-[1fr_auto] ${
                    selected
                      ? "border-[var(--elaina-gold)]/50 bg-[var(--elaina-gold)]/10"
                      : "border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20"
                  }`}
                >
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="font-black">{session.adapter}</span>
                      <span className={`text-[10px] font-black ${lifecycleTone(session.status)}`}>
                        {session.status}
                      </span>
                      {session.pid && (
                        <span className="font-mono text-[10px] text-sky-300">pid {session.pid}</span>
                      )}
                    </div>
                    <div className="mt-1 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                      {session.session_id} · {compactPath(session.worktree_path ?? session.workspace_root)}
                    </div>
                    <div className="mt-1 truncate text-[10px] text-[var(--elaina-text-muted)]">
                      {session.current_step ?? "idle"} · {session.updated_at}
                    </div>
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <ServiceButton label="Inspect" onClick={() => onInspectCodingAgentSession(session.session_id)} />
                    <ServiceButton
                      label="Cancel"
                      disabled={!isActiveCodingStatus(session.status)}
                      onClick={() => onCancelCodingAgentSession(session)}
                    />
                    <ServiceButton
                      label="Discard"
                      disabled={session.status === "archived"}
                      onClick={() => onDiscardCodingAgentSession(session)}
                    />
                  </div>
                </div>
              );
            })}
            {codingAgentSessions && codingSessions.length === 0 && <EmptyLine text="暂无 coding-agent sessions。" />}
            {codingDiagnostics.length > 0 && developerMode && (
              <CollapsibleLog 
                title="Diagnostics (Developer)" 
                content={codingDiagnostics.slice(0, 5).join("\n")} 
                type="error" 
              />
            )}
          </div>

          <div className="grid gap-3">
            {selectedCodingSession ? (
              <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="font-black text-[var(--elaina-gold)]">
                    {selectedCodingSession.adapter} / {selectedCodingSession.status}
                  </span>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="font-mono text-[10px] text-[var(--elaina-text-muted)]">
                      {selectedCodingSession.session_id}
                    </span>
                    <ServiceButton label="Message" onClick={() => onSendCodingAgentMessage(selectedCodingSession)} />
                    <ServiceButton
                      label="Approve"
                      disabled={!selectedHasPendingApproval}
                      onClick={() => onApproveCodingAgentStep(selectedCodingSession, true)}
                    />
                    <ServiceButton
                      label="Reject"
                      disabled={!selectedHasPendingApproval}
                      onClick={() => onApproveCodingAgentStep(selectedCodingSession, false)}
                    />
                  </div>
                </div>
                <div className="mt-3 grid grid-cols-2 gap-2">
                  <MiniStat label="Branch" value={selectedCodingSession.worktree_branch ?? "-"} />
                  <MiniStat label="Worktree" value={compactPath(selectedCodingSession.worktree_path)} />
                  <MiniStat label="PID" value={`${selectedCodingSession.pid ?? "-"}`} />
                  <MiniStat label="Exit" value={`${selectedCodingSession.exit_code ?? "-"}`} />
                </div>
                {(() => {
                  const pending = selectedCodingSession.pending_approval as Record<string, unknown> | null;
                  const ctx = pending?.context as any;
                  const crd = pending?.card as any;
                  const cardData = ctx ?? crd ?? null;
                  if (cardData?.adapter_icon || cardData?.adapter_label || cardData?.may_do || cardData?.will_not_do) {
                    return (
                      <div className="mt-3">
                        <PlanCardPreview card={cardData} />
                      </div>
                    );
                  }
                  if (pending && developerMode) {
                    return (
                      <CollapsibleLog 
                        title="Pending Request (Raw)" 
                        content={formatUnknown(pending)} 
                        type="default" 
                      />
                    );
                  }
                  return null;
                })()}

                {developerMode && Boolean(selectedCodingSession.last_control_result) && (
                  <CollapsibleLog 
                    title="Control Result" 
                    content={formatUnknown(selectedCodingSession.last_control_result)} 
                    type="default" 
                  />
                )}
                
                {(codingAgentSessionDetail?.log_tail || selectedCodingSession.last_stderr_tail) && developerMode && (
                  <CollapsibleLog 
                    title="Stderr Tail" 
                    content={codingAgentSessionDetail?.log_tail || selectedCodingSession.last_stderr_tail || "(empty log)"} 
                    type="default" 
                  />
                )}
              </div>
            ) : (
              <EmptyLine text="选择一个 coding session 查看详情。" />
            )}

            {codingAgentDiff && (
              <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="font-black text-[var(--elaina-gold)]">Diff</span>
                  <span className="font-mono text-[10px] text-sky-300">
                    {codingAgentDiff.file_count} files {codingAgentDiff.diff_truncated ? "· truncated" : ""}
                  </span>
                </div>
                <div className="mt-2 grid gap-1">
                  {codingAgentDiff.changed_files.slice(0, 6).map((file) => (
                    <div key={file} className="truncate rounded-lg border border-[var(--elaina-border-glass)] bg-black/20 px-2 py-1 font-mono text-[10px] text-[var(--elaina-text-muted)]">
                      {file}
                    </div>
                  ))}
                </div>
                {developerMode && (codingAgentDiff.diff_text || codingAgentSessionDetail?.diff_summary) && (
                  <CollapsibleLog 
                    title="Diff Text" 
                    content={codingAgentDiff.diff_text || codingAgentSessionDetail?.diff_summary || "(empty diff)"} 
                    type="default" 
                  />
                )}
              </div>
            )}

            {codingAgentArtifacts && codingAgentArtifacts.artifacts.length > 0 && (
              <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
                <div className="mb-2 font-black text-[var(--elaina-gold)]">Artifacts</div>
                <div className="grid gap-1">
                  {codingAgentArtifacts.artifacts.slice(0, 8).map((artifact) => (
                    <div key={artifact} className="truncate rounded-lg border border-[var(--elaina-border-glass)] bg-black/20 px-2 py-1 font-mono text-[10px] text-[var(--elaina-text-muted)]">
                      {artifact}
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        </div>
      </Panel>

      {/* ── Start Session Modal ── */}
      {startSessionForm && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm" onMouseDown={(e) => e.stopPropagation()}>
          <div className="w-full max-w-md rounded-2xl border border-[var(--elaina-border-glass)] bg-[#120d20] p-5 shadow-2xl">
            <div className="mb-4 flex items-center justify-between">
              <span className="text-sm font-bold text-[var(--elaina-gold)]">启动 Coding Session</span>
              <button onClick={onCloseStartSessionForm} className="text-[var(--elaina-text-muted)] hover:text-white text-lg cursor-pointer">×</button>
            </div>
            <StartSessionFormInner
              form={startSessionForm}
              onSubmit={onSubmitStartSession}
              onCancel={onCloseStartSessionForm}
            />
          </div>
        </div>
      )}

      {/* ── Send Message Modal ── */}
      {sendMessageForm && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm" onMouseDown={(e) => e.stopPropagation()}>
          <div className="w-full max-w-md rounded-2xl border border-[var(--elaina-border-glass)] bg-[#120d20] p-5 shadow-2xl">
            <div className="mb-4 flex items-center justify-between">
              <span className="text-sm font-bold text-[var(--elaina-gold)]">发送消息</span>
              <button onClick={onCloseSendMessageForm} className="text-[var(--elaina-text-muted)] hover:text-white text-lg cursor-pointer">×</button>
            </div>
            <SendMessageFormInner
              form={sendMessageForm}
              onSubmit={onSubmitSendMessage}
              onCancel={onCloseSendMessageForm}
            />
          </div>
        </div>
      )}

      {/* ── Approve Step Modal ── */}
      {approveStepForm && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm" onMouseDown={(e) => e.stopPropagation()}>
          <div className="w-full max-w-md rounded-2xl border border-[var(--elaina-border-glass)] bg-[#120d20] p-5 shadow-2xl">
            <div className="mb-4 flex items-center justify-between">
              <span className="text-sm font-bold text-[var(--elaina-gold)]">
                {approveStepForm.granted ? "批准" : "拒绝"} 操作 — {approveStepForm.actionKind}
              </span>
              <button onClick={onCloseApproveStepForm} className="text-[var(--elaina-text-muted)] hover:text-white text-lg cursor-pointer">×</button>
            </div>
            <ApproveStepFormInner
              form={approveStepForm}
              onSubmit={onSubmitApproveStep}
              onCancel={onCloseApproveStepForm}
            />
          </div>
        </div>
      )}
    </div>
  );
};
