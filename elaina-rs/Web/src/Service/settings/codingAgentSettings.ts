import { useState } from "react";
import {
  commandBus,
  type CodingAgentApprovalKind,
  type CodingAgentArtifactsResult,
  type CodingAgentDiffSummary,
  type CodingAgentSession,
  type CodingAgentSessionDetail,
  type CodingAgentSessionList,
  type PlatformSupportSnapshot,
} from "../commandBus";
import type { NoticeFn } from "./settingsControllerTypes";

const CODING_AGENT_APPROVAL_KINDS: CodingAgentApprovalKind[] = [
  "start_session",
  "merge_to_base",
  "commit",
  "push",
  "reset",
  "delete",
  "dependency_install",
  "dangerous_command",
];

const asRecord = (value: unknown): Record<string, unknown> | null =>
  value && typeof value === "object" && !Array.isArray(value) ? value as Record<string, unknown> : null;

const stringField = (value: unknown, keys: string[]) => {
  const record = asRecord(value);
  if (!record) return "";
  for (const key of keys) {
    const candidate = record[key];
    if (typeof candidate === "string" && candidate.trim()) return candidate.trim();
  }
  return "";
};

const normalizeApprovalKind = (value: string): CodingAgentApprovalKind =>
  CODING_AGENT_APPROVAL_KINDS.includes(value as CodingAgentApprovalKind)
    ? value as CodingAgentApprovalKind
    : "dangerous_command";

interface UseCodingAgentSettingsParams {
  platformCompatibility: PlatformSupportSnapshot | null;
  showSystemNotice: NoticeFn;
}

export function useCodingAgentSettings({
  platformCompatibility,
  showSystemNotice,
}: UseCodingAgentSettingsParams) {
  const [codingAgentSessions, setCodingAgentSessions] = useState<CodingAgentSessionList | null>(null);
  const [codingAgentSessionDetail, setCodingAgentSessionDetail] = useState<CodingAgentSessionDetail | null>(null);
  const [codingAgentDiff, setCodingAgentDiff] = useState<CodingAgentDiffSummary | null>(null);
  const [codingAgentArtifacts, setCodingAgentArtifacts] = useState<CodingAgentArtifactsResult | null>(null);

  const refreshCodingAgentSessions = async () => {
    try {
      const sessions = await commandBus.readCodingAgentSessions({ limit: 20, includeArchived: true });
      setCodingAgentSessions(sessions);
      showSystemNotice("Coding-agent sessions 已刷新。", 2500);
    } catch (err) {
      showSystemNotice(`Coding-agent sessions 刷新失败: ${err}`, 5000);
    }
  };

  const inspectCodingAgentSession = async (sessionId: string) => {
    try {
      const [detail, diff, artifacts] = await Promise.all([
        commandBus.readCodingAgentSession(sessionId),
        commandBus.collectCodingAgentDiff(sessionId),
        commandBus.collectCodingAgentArtifacts(sessionId),
      ]);
      setCodingAgentSessionDetail(detail);
      setCodingAgentDiff(diff);
      setCodingAgentArtifacts(artifacts);
      showSystemNotice(`已读取 coding session ${sessionId}。`, 2500);
    } catch (err) {
      showSystemNotice(`读取 coding session 失败: ${err}`, 5000);
    }
  };

  const startCodingAgentSession = async () => {
    const goal = window.prompt("Coding agent goal", "Inspect the workspace and report status.");
    if (!goal?.trim()) return;
    const defaultRoot = platformCompatibility?.asset_scope_root ||
      (platformCompatibility?.os === "linux" ? "~/Elaina" : "F:/Elaina");
    const workspaceRoot = window.prompt("Workspace root", defaultRoot) ?? defaultRoot;
    const adapterInput = window.prompt("Adapter", "fake") ?? "fake";
    const adapter = adapterInput.trim() || "fake";
    if (adapter !== "fake") {
      const approved = window.confirm(
        `Start ${adapter} from a dedicated coding-agent worktree? Mutation still uses ask_before_mutation.`,
      );
      if (!approved) return;
    }
    try {
      await commandBus.startCodingAgentSession({
        adapter,
        goal: goal.trim(),
        workspaceRoot: workspaceRoot.trim() || defaultRoot,
        approvalPolicy: "ask_before_mutation",
      });
      const sessions = await commandBus.readCodingAgentSessions({ limit: 20, includeArchived: true });
      setCodingAgentSessions(sessions);
      showSystemNotice(`${adapter} coding-agent session 已启动。`, 3000);
    } catch (err) {
      showSystemNotice(`启动 coding-agent session 失败: ${err}`, 6000);
    }
  };

  const cancelCodingAgentSession = async (session: CodingAgentSession) => {
    if (!window.confirm(`Cancel coding session ${session.session_id}?`)) return;
    try {
      await commandBus.cancelCodingAgentSession(session.session_id, session.adapter);
      await refreshCodingAgentSessions();
      showSystemNotice(`已取消 ${session.session_id}。`, 3000);
    } catch (err) {
      showSystemNotice(`取消 coding session 失败: ${err}`, 6000);
    }
  };

  const discardCodingAgentSession = async (session: CodingAgentSession) => {
    if (!window.confirm(`Discard coding session ${session.session_id}?`)) return;
    try {
      await commandBus.discardCodingAgentSession(
        session.session_id,
        session.adapter,
        session.workspace_root,
      );
      await refreshCodingAgentSessions();
      showSystemNotice(`已归档 ${session.session_id}。`, 3000);
    } catch (err) {
      showSystemNotice(`归档 coding session 失败: ${err}`, 6000);
    }
  };

  const sendCodingAgentMessage = async (session: CodingAgentSession) => {
    const text = window.prompt("Message for coding agent", "");
    if (!text?.trim()) return;
    try {
      await commandBus.sendCodingAgentMessage(session.session_id, session.adapter, text.trim());
      await inspectCodingAgentSession(session.session_id);
      showSystemNotice(`已发送消息到 ${session.session_id}。`, 3000);
    } catch (err) {
      showSystemNotice(`发送 coding-agent 消息失败: ${err}`, 6000);
    }
  };

  const approveCodingAgentStep = async (session: CodingAgentSession, granted: boolean) => {
    if (!session.pending_approval) {
      showSystemNotice("当前 session 没有 pending approval。", 4000);
      return;
    }

    const inferredApprovalId = stringField(session.pending_approval, ["approval_id", "id"]);
    const approvalId = inferredApprovalId || window.prompt("Approval ID", "")?.trim() || "";
    if (!approvalId) return;

    const inferredKind = normalizeApprovalKind(stringField(session.pending_approval, ["action_kind", "kind"]));
    const kindInput = window.prompt("Approval action kind", inferredKind) ?? inferredKind;
    const actionKind = normalizeApprovalKind(kindInput.trim());
    const targetRoot = actionKind === "merge_to_base"
      ? session.workspace_root
      : session.worktree_path ?? session.workspace_root;
    const decisionLabel = granted ? "approve" : "reject";
    if (!window.confirm(`${decisionLabel} ${actionKind} for ${session.session_id}?`)) return;
    const note = window.prompt("Approval note", granted ? "Approved from OS Console." : "Rejected from OS Console.") ?? undefined;

    try {
      await commandBus.approveCodingAgentStep({
        sessionId: session.session_id,
        adapter: session.adapter,
        approvalId,
        granted,
        actionKind,
        workspaceRoot: targetRoot,
        note: note?.trim() || undefined,
        context: session.pending_approval,
      });
      await inspectCodingAgentSession(session.session_id);
      showSystemNotice(`已${granted ? "批准" : "拒绝"} ${approvalId}。`, 3500);
    } catch (err) {
      showSystemNotice(`处理 coding-agent approval 失败: ${err}`, 7000);
    }
  };

  return {
    codingAgentSessions,
    codingAgentSessionDetail,
    codingAgentDiff,
    codingAgentArtifacts,
    setCodingAgentSessions,
    refreshCodingAgentSessions,
    inspectCodingAgentSession,
    startCodingAgentSession,
    cancelCodingAgentSession,
    discardCodingAgentSession,
    sendCodingAgentMessage,
    approveCodingAgentStep,
  };
}
