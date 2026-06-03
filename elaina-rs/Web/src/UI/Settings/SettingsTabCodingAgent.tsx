import type {
  CodingAgentArtifactsResult,
  CodingAgentDiffSummary,
  CodingAgentSession,
  CodingAgentSessionDetail,
  CodingAgentSessionList,
} from "../../Service/commandBus";
import type { SettingsTab } from "../../Service/settingsTypes";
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
} from "./SettingsComponents";

interface SettingsTabCodingAgentProps {
  settingsTab: SettingsTab;
  developerMode: boolean;
  codingAgentSessions: CodingAgentSessionList | null;
  codingAgentSessionDetail: CodingAgentSessionDetail | null;
  codingAgentDiff: CodingAgentDiffSummary | null;
  codingAgentArtifacts: CodingAgentArtifactsResult | null;
  onRefreshCodingAgentSessions: () => void;
  onInspectCodingAgentSession: (sessionId: string) => void;
  onStartCodingAgentSession: () => void;
  onCancelCodingAgentSession: (session: CodingAgentSession) => void;
  onDiscardCodingAgentSession: (session: CodingAgentSession) => void;
  onSendCodingAgentMessage: (session: CodingAgentSession) => void;
  onApproveCodingAgentStep: (session: CodingAgentSession, granted: boolean) => void;
}

export const SettingsTabCodingAgent = ({
  settingsTab,
  developerMode,
  codingAgentSessions,
  codingAgentSessionDetail,
  codingAgentDiff,
  codingAgentArtifacts,
  onRefreshCodingAgentSessions,
  onInspectCodingAgentSession,
  onStartCodingAgentSession,
  onCancelCodingAgentSession,
  onDiscardCodingAgentSession,
  onSendCodingAgentMessage,
  onApproveCodingAgentStep,
}: SettingsTabCodingAgentProps) => {
  if (settingsTab !== "coding") return null;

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
            <MiniStat label="Enabled" value={codingAgentSessions?.enabled ? "yes" : "no"} />
            <MiniStat label="Sessions" value={`${codingAgentSessions?.total ?? codingSessions.length}`} />
            <MiniStat label="Active" value={`${activeCodingSessions}`} />
            <MiniStat label="Selected" value={selectedCodingSession?.adapter ?? "none"} />
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            <ServiceButton label="Refresh" onClick={onRefreshCodingAgentSessions} />
            <ServiceButton label="Start" onClick={onStartCodingAgentSession} />
          </div>
        </div>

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
            {codingSessions.length === 0 && <EmptyLine text="暂无 coding-agent sessions。" />}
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
    </div>
  );
};
