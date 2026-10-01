import { useRef, useState } from "react";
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

// ── Form state types ──────────────────────────────────────────────

export interface StartSessionForm {
  goal: string;
  workspaceRoot: string;
  adapter: string;
}

export interface SendMessageForm {
  session: CodingAgentSession;
  text: string;
}

export interface ApproveStepForm {
  session: CodingAgentSession;
  approvalId: string;
  actionKind: CodingAgentApprovalKind;
  granted: boolean;
  note: string;
}

// ── Hook ───────────────────────────────────────────────────────────

interface UseCodingAgentSettingsParams {
  platformCompatibility: PlatformSupportSnapshot | null;
  showSystemNotice: NoticeFn;
  confirmAction: (message: string, options?: { confirmLabel?: string; danger?: boolean }) => Promise<boolean>;
}

export function useCodingAgentSettings({
  platformCompatibility,
  showSystemNotice,
  confirmAction,
}: UseCodingAgentSettingsParams) {
  const codingSessionsRequestRevision = useRef(0);
  const [codingAgentSessionsStatus, setCodingAgentSessionsStatus] = useState<"unavailable" | "loading" | "ready" | "error">("unavailable");
  const [codingAgentSessionsError, setCodingAgentSessionsError] = useState("");
  const [codingAgentSessions, setCodingAgentSessions] = useState<CodingAgentSessionList | null>(null);
  const [codingAgentSessionDetail, setCodingAgentSessionDetail] = useState<CodingAgentSessionDetail | null>(null);
  const [codingAgentDiff, setCodingAgentDiff] = useState<CodingAgentDiffSummary | null>(null);
  const [codingAgentArtifacts, setCodingAgentArtifacts] = useState<CodingAgentArtifactsResult | null>(null);

  // ── Form states ──────────────────────────────────────────────────

  const [startSessionForm, setStartSessionForm] = useState<StartSessionForm | null>(null);
  const [sendMessageForm, setSendMessageForm] = useState<SendMessageForm | null>(null);
  const [approveStepForm, setApproveStepForm] = useState<ApproveStepForm | null>(null);

  const loadCodingAgentSessions = async () => {
    const revision = ++codingSessionsRequestRevision.current;
    setCodingAgentSessionsStatus("loading");
    setCodingAgentSessionsError("");
    try {
      const sessions = await commandBus.readCodingAgentSessions({ limit: 20, includeArchived: true });
      if (codingSessionsRequestRevision.current !== revision) return;
      setCodingAgentSessions(sessions);
      setCodingAgentSessionsStatus("ready");
    } catch (err) {
      if (codingSessionsRequestRevision.current !== revision) return;
      setCodingAgentSessionsStatus("error");
      setCodingAgentSessionsError(String(err));
      throw err;
    }
  };

  const refreshCodingAgentSessions = async () => {
    try {
      await loadCodingAgentSessions();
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

  // ── Start session form ───────────────────────────────────────────

  const openStartSessionForm = () => {
    const defaultRoot = platformCompatibility?.asset_scope_root ||
      (platformCompatibility?.os === "linux" ? "~/Elaina" : ".");
    setStartSessionForm({
      goal: "Inspect the workspace and report status.",
      workspaceRoot: defaultRoot,
      adapter: "fake",
    });
  };

  const submitStartSession = async (form: StartSessionForm) => {
    setStartSessionForm(null);
    if (!form.goal.trim()) return;
    const adapter = form.adapter.trim() || "fake";
    const defaultRoot = platformCompatibility?.asset_scope_root ||
      (platformCompatibility?.os === "linux" ? "~/Elaina" : ".");
    if (adapter !== "fake") {
      const approved = await confirmAction(
        `启动 ${adapter} 将从专属 worktree 运行。变更操作仍会先请求确认。`,
        { confirmLabel: "启动" },
      );
      if (!approved) return;
    }
    try {
      await commandBus.startCodingAgentSession({
        adapter,
        goal: form.goal.trim(),
        workspaceRoot: form.workspaceRoot.trim() || defaultRoot,
        approvalPolicy: "ask_before_mutation",
      });
      await loadCodingAgentSessions();
      showSystemNotice(`${adapter} coding-agent session 已启动。`, 3000);
    } catch (err) {
      showSystemNotice(`启动 coding-agent session 失败: ${err}`, 6000);
    }
  };

  // ── Cancel / Discard (confirmAction) ─────────────────────────────

  const cancelCodingAgentSession = async (session: CodingAgentSession) => {
    const approved = await confirmAction(`确定取消 coding session ${session.session_id}？`, { confirmLabel: "取消会话", danger: true });
    if (!approved) return;
    try {
      await commandBus.cancelCodingAgentSession(session.session_id, session.adapter);
      await refreshCodingAgentSessions();
      showSystemNotice(`已取消 ${session.session_id}。`, 3000);
    } catch (err) {
      showSystemNotice(`取消 coding session 失败: ${err}`, 6000);
    }
  };

  const discardCodingAgentSession = async (session: CodingAgentSession) => {
    const approved = await confirmAction(`确定归档 coding session ${session.session_id}？此操作无法撤销。`, { confirmLabel: "归档", danger: true });
    if (!approved) return;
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

  // ── Send message form ────────────────────────────────────────────

  const openSendMessageForm = (session: CodingAgentSession) => {
    setSendMessageForm({ session, text: "" });
  };

  const submitSendMessage = async (form: SendMessageForm) => {
    setSendMessageForm(null);
    if (!form.text.trim()) return;
    try {
      await commandBus.sendCodingAgentMessage(form.session.session_id, form.session.adapter, form.text.trim());
      await inspectCodingAgentSession(form.session.session_id);
      showSystemNotice(`已发送消息到 ${form.session.session_id}。`, 3000);
    } catch (err) {
      showSystemNotice(`发送 coding-agent 消息失败: ${err}`, 6000);
    }
  };

  // ── Approve step form ────────────────────────────────────────────

  const openApproveStepForm = (session: CodingAgentSession, granted: boolean) => {
    if (!session.pending_approval) {
      showSystemNotice("当前 session 没有 pending approval。", 4000);
      return;
    }
    const inferredApprovalId = stringField(session.pending_approval, ["approval_id", "id"]);
    const inferredKind = normalizeApprovalKind(stringField(session.pending_approval, ["action_kind", "kind"]));
    setApproveStepForm({
      session,
      approvalId: inferredApprovalId,
      actionKind: inferredKind,
      granted,
      note: granted ? "Approved from Settings." : "Rejected from Settings.",
    });
  };

  const submitApproveStep = async (form: ApproveStepForm) => {
    setApproveStepForm(null);
    if (!form.approvalId.trim()) return;
    const actionKind = normalizeApprovalKind(form.actionKind);
    const targetRoot = actionKind === "merge_to_base"
      ? form.session.workspace_root
      : form.session.worktree_path ?? form.session.workspace_root;

    const approved = await confirmAction(
      `确定${form.granted ? "批准" : "拒绝"} ${actionKind} 操作？\nSession: ${form.session.session_id}\nWorkspace: ${targetRoot}`,
      { confirmLabel: form.granted ? "批准" : "拒绝", danger: !form.granted },
    );
    if (!approved) return;

    try {
      await commandBus.approveCodingAgentStep({
        sessionId: form.session.session_id,
        adapter: form.session.adapter,
        approvalId: form.approvalId.trim(),
        granted: form.granted,
        actionKind,
        workspaceRoot: targetRoot,
        note: form.note.trim() || undefined,
        context: form.session.pending_approval,
      });
      await inspectCodingAgentSession(form.session.session_id);
      showSystemNotice(`已${form.granted ? "批准" : "拒绝"} ${form.approvalId.trim()}。`, 3500);
    } catch (err) {
      showSystemNotice(`处理 coding-agent approval 失败: ${err}`, 7000);
    }
  };

  return {
    codingAgentSessionsStatus,
    codingAgentSessionsError,
    loadCodingAgentSessions,
    codingAgentSessions,
    codingAgentSessionDetail,
    codingAgentDiff,
    codingAgentArtifacts,
    setCodingAgentSessions,
    refreshCodingAgentSessions,
    inspectCodingAgentSession,
    cancelCodingAgentSession,
    discardCodingAgentSession,

    // Start session form
    startSessionForm,
    openStartSessionForm,
    submitStartSession,
    closeStartSessionForm: () => setStartSessionForm(null),

    // Send message form
    sendMessageForm,
    openSendMessageForm,
    submitSendMessage,
    closeSendMessageForm: () => setSendMessageForm(null),

    // Approve step form
    approveStepForm,
    openApproveStepForm,
    submitApproveStep,
    closeApproveStepForm: () => setApproveStepForm(null),
  };
}
