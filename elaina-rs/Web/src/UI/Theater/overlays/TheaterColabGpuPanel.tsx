import React, { useCallback, useEffect, useState } from "react";
import {
  MANAGED_COLAB_PROVIDER_ID,
  MANAGED_COLAB_WORKFLOW_ID,
  theaterApi,
  type ColabAccountConfig,
  type ColabComfyConfig,
  type ColabComfyStatusSnapshot,
} from "../../../Service/theaterApi";
import { GrimoireButton, GrimoireCheckbox } from "../../Grimoire/GrimoireControls";

const ALL_GPU_TIERS = ["L4", "G4", "A100", "H100", "T4"] as const;

const GPU_TIER_META: Record<string, { label: string; hint: string }> = {
  L4: { label: "L4 (24GB)", hint: "主力推荐 · 性价比最高" },
  G4: { label: "G4 (24GB)", hint: "次选 · RTX Pro 架构" },
  A100: { label: "A100 (40GB)", hint: "高算力 · 耗额稍快" },
  H100: { label: "H100 (80GB)", hint: "旗舰 · 耗额最快" },
  T4: { label: "T4 (16GB)", hint: "旧卡较慢 · 默认不加入队列" },
};

const ANIMA_VARIANTS = [
  {
    file: "anima-aesthetic-v1.1.safetensors",
    label: "Anima Aesthetic v1.1（推荐 · 最新美学微调）",
  },
  {
    file: "anima-preview3-base.safetensors",
    label: "Anima Preview3 Base（Anima3 原版）",
  },
  {
    file: "anima-base-v1.0.safetensors",
    label: "Anima Base v1.0（标准基座）",
  },
  {
    file: "anima-turbo-v1.2b.safetensors",
    label: "Anima Turbo v1.2b（10 步极速出图）",
  },
] as const;

function formatPhaseBadge(phase: string): { label: string; cls: string } {
  switch (phase) {
    case "ready":
      return {
        label: "● 已就绪",
        cls: "bg-[#E6F4EB] text-[#1F5E38] border-[#9FD3B2]",
      };
    case "grabbing":
      return {
        label: "◌ 自动抢卡中",
        cls: "bg-[#FFF4DE] text-[#8A5410] border-[#E4C27D]",
      };
    case "bootstrapping":
      return {
        label: "◌ 部署 ComfyUI + Anima",
        cls: "bg-[#FFF4DE] text-[#8A5410] border-[#E4C27D]",
      };
    case "tunneling":
      return {
        label: "◌ 建立 SSH 加密隧道",
        cls: "bg-[#EEF3FB] text-[#284E86] border-[#B2C7E8]",
      };
    case "stopping":
      return {
        label: "◌ 正在停机释放",
        cls: "bg-[#F3ECE2] text-[#6B5A45] border-[#D7C6AC]",
      };
    case "error":
      return {
        label: "▲ 异常",
        cls: "bg-[#FCECEB] text-[#8E2A2A] border-[#E5B4B1]",
      };
    default:
      return {
        label: "○ 空闲未启动",
        cls: "bg-[#F4EEE2] text-[#6D5B45] border-[#D8C5A5]",
      };
  }
}

function formatOutcomeBadge(outcome: string): { label: string; cls: string } {
  switch (outcome) {
    case "allocated":
      return { label: "抢到卡", cls: "text-[#1F6A3B] font-semibold" };
    case "trying":
      return { label: "申请中…", cls: "text-[#8A5410]" };
    case "timeout":
      return { label: "超时切档", cls: "text-[#9A5B14]" };
    case "cancelled":
      return { label: "已取消", cls: "text-[#7A6B57]" };
    default:
      return { label: "未分配", cls: "text-[#9A3333]" };
  }
}

export interface TheaterColabGpuPanelProps {
  isManagedSelected: boolean;
  onUseManagedProvider: () => void;
  onWorkflowsMayHaveChanged?: () => void;
}

export const TheaterColabGpuPanel: React.FC<TheaterColabGpuPanelProps> = ({
  isManagedSelected,
  onUseManagedProvider,
  onWorkflowsMayHaveChanged,
}) => {
  const [expanded, setExpanded] = useState(isManagedSelected);
  const [config, setConfig] = useState<ColabComfyConfig | null>(null);
  const [status, setStatus] = useState<ColabComfyStatusSnapshot | null>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [refreshingAccounts, setRefreshingAccounts] = useState(false);
  const [actionBusy, setActionBusy] = useState(false);
  const [feedback, setFeedback] = useState<string | null>(null);
  const [showLogs, setShowLogs] = useState(false);
  const [showAdvanced, setShowAdvanced] = useState(false);
  const [newAccName, setNewAccName] = useState("");
  const [newAccCmd, setNewAccCmd] = useState("");
  const [hfTokenDraft, setHfTokenDraft] = useState("");
  const [dirty, setDirty] = useState(false);

  useEffect(() => {
    if (isManagedSelected) setExpanded(true);
  }, [isManagedSelected]);

  const loadState = useCallback(async () => {
    setLoading(true);
    try {
      const res = await theaterApi.getColabState();
      setConfig({ ...res.config, hfToken: "" });
      setStatus(res.status);
      setHfTokenDraft("");
      setDirty(false);
    } catch (err) {
      setFeedback(`读取 Colab 管理状态失败：${String(err)}`);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadState();
  }, [loadState]);

  // Listen to live status pushes emitted from Rust via useTheaterEventStream
  useEffect(() => {
    const handler = (ev: Event) => {
      const detail = (ev as CustomEvent<ColabComfyStatusSnapshot>).detail;
      if (!detail) return;
      setStatus(detail);
      if (detail.phase === "ready") {
        onWorkflowsMayHaveChanged?.();
      }
    };
    window.addEventListener("elaina:theater-colab-status", handler);
    return () => window.removeEventListener("elaina:theater-colab-status", handler);
  }, [onWorkflowsMayHaveChanged]);

  // Poll gently while actively grabbing/bootstrapping/tunneling or ready (for idle timer)
  useEffect(() => {
    const phase = status?.phase ?? "idle";
    const intervalMs =
      phase === "grabbing" || phase === "bootstrapping" || phase === "tunneling"
        ? 3000
        : phase === "ready"
          ? 15000
          : 0;
    if (!intervalMs) return;
    const timer = window.setInterval(() => {
      void theaterApi
        .getColabState()
        .then((res) => setStatus(res.status))
        .catch(() => {});
    }, intervalMs);
    return () => window.clearInterval(timer);
  }, [status?.phase]);

  const updateConfig = (updater: (prev: ColabComfyConfig) => ColabComfyConfig) => {
    setConfig((prev) => (prev ? updater(prev) : prev));
    setDirty(true);
  };

  const handleSaveConfig = async (silent = false): Promise<boolean> => {
    if (!config) return false;
    setSaving(true);
    if (!silent) setFeedback(null);
    try {
      const trimmedToken = hfTokenDraft.trim();
      const payloadConfig: ColabComfyConfig = {
        ...config,
        hfToken: trimmedToken,
      };
      const res = await theaterApi.saveColabConfig(payloadConfig);
      setConfig({ ...res.config, hfToken: "" });
      setStatus(res.status);
      setHfTokenDraft("");
      setDirty(false);
      if (!silent) {
        setFeedback(
          trimmedToken
            ? "已保存 Colab 抢卡配置，并安全更新了 HuggingFace Token。"
            : "已保存 Colab 抢卡队列与实例配置。",
        );
      }
      return true;
    } catch (err) {
      setFeedback(`保存配置失败：${String(err)}`);
      return false;
    } finally {
      setSaving(false);
    }
  };

  const handleClearHfToken = async () => {
    if (!config || saving) return;
    setSaving(true);
    setFeedback(null);
    try {
      const res = await theaterApi.saveColabConfig(
        { ...config, hfToken: "" },
        { clearHfToken: true },
      );
      setConfig({ ...res.config, hfToken: "" });
      setStatus(res.status);
      setHfTokenDraft("");
      setDirty(false);
      setFeedback("已清除独立保存的 HuggingFace Token。");
    } catch (err) {
      setFeedback(`清除 HF Token 失败：${String(err)}`);
    } finally {
      setSaving(false);
    }
  };

  const handleStartGrab = async () => {
    if (actionBusy) return;
    setActionBusy(true);
    setFeedback(null);
    try {
      if (dirty && config) {
        const ok = await handleSaveConfig(true);
        if (!ok) return;
      }
      const res = await theaterApi.startColabGrab();
      setStatus(res.status);
      setShowLogs(true);
      setFeedback("已启动云端自动抢卡队列：按 L4 优先跨账号轮番申请并自动拉起 ComfyUI + Anima。");
    } catch (err) {
      setFeedback(`启动抢卡失败：${String(err)}`);
    } finally {
      setActionBusy(false);
    }
  };

  const handleCancelGrab = async () => {
    if (actionBusy) return;
    setActionBusy(true);
    try {
      const res = await theaterApi.cancelColabGrab();
      setStatus(res.status);
      setFeedback("已发送取消信号，当前尝试结束后停止队列。");
    } catch (err) {
      setFeedback(`取消失败：${String(err)}`);
    } finally {
      setActionBusy(false);
    }
  };

  const handleStopInstance = async (opts?: {
    stopRemoteVm?: boolean;
    command?: string;
    sessionName?: string;
  }) => {
    if (actionBusy) return;
    setActionBusy(true);
    setFeedback(null);
    try {
      const res = await theaterApi.stopColab({
        stopRemoteVm: opts?.stopRemoteVm ?? true,
        command: opts?.command,
        sessionName: opts?.sessionName,
      });
      setStatus(res.status);
      setFeedback(
        opts?.sessionName
          ? `已请求停止远程会话「${opts.sessionName}」。`
          : "已断开 SSH 隧道并释放远程 Colab GPU 实例（停止计费）。",
      );
    } catch (err) {
      setFeedback(`停止实例失败：${String(err)}`);
    } finally {
      setActionBusy(false);
    }
  };

  const handleRefreshAccounts = async () => {
    if (refreshingAccounts) return;
    setRefreshingAccounts(true);
    setFeedback(null);
    try {
      if (dirty && config) {
        await handleSaveConfig(true);
      }
      const res = await theaterApi.refreshColabAccounts();
      setStatus(res.status);
      setFeedback(`已刷新 ${res.accountUsages.length} 个账号的配额与远程运行会话。`);
    } catch (err) {
      setFeedback(`刷新账号状态失败：${String(err)}`);
    } finally {
      setRefreshingAccounts(false);
    }
  };

  const handleAttachRemoteSession = async (
    command: string,
    account: string,
    sessionName: string,
    gpu?: string | null,
  ) => {
    if (actionBusy) return;
    setActionBusy(true);
    setFeedback(null);
    try {
      const res = await theaterApi.attachColabSession({
        command,
        account,
        sessionName,
        gpu: gpu ?? undefined,
      });
      setStatus(res.status);
      setShowLogs(true);
      setFeedback(`正在挂载已有会话「${sessionName}」并拉起 ComfyUI SSH 隧道……`);
    } catch (err) {
      setFeedback(`挂载失败：${String(err)}`);
    } finally {
      setActionBusy(false);
    }
  };

  const toggleGpuTier = (gpu: string) => {
    updateConfig((prev) => {
      const exists = prev.gpuPriority.includes(gpu);
      const next = exists
        ? prev.gpuPriority.filter((g) => g !== gpu)
        : [...prev.gpuPriority, gpu];
      return { ...prev, gpuPriority: next };
    });
  };

  const moveGpuTier = (gpu: string, delta: -1 | 1) => {
    updateConfig((prev) => {
      const idx = prev.gpuPriority.indexOf(gpu);
      if (idx < 0) return prev;
      const target = idx + delta;
      if (target < 0 || target >= prev.gpuPriority.length) return prev;
      const next = [...prev.gpuPriority];
      const [item] = next.splice(idx, 1);
      next.splice(target, 0, item);
      return { ...prev, gpuPriority: next };
    });
  };

  const updateAccount = (index: number, patch: Partial<ColabAccountConfig>) => {
    updateConfig((prev) => {
      const next = prev.accounts.map((acc, i) => (i === index ? { ...acc, ...patch } : acc));
      return { ...prev, accounts: next };
    });
  };

  const removeAccount = (index: number) => {
    updateConfig((prev) => ({
      ...prev,
      accounts: prev.accounts.filter((_, i) => i !== index),
    }));
  };

  const addAccount = () => {
    const cmd = newAccCmd.trim();
    if (!cmd) return;
    const name = newAccName.trim() || cmd;
    updateConfig((prev) => ({
      ...prev,
      accounts: [...prev.accounts, { name, command: cmd, enabled: true }],
    }));
    setNewAccName("");
    setNewAccCmd("");
  };

  const phase = status?.phase ?? "idle";
  const badge = formatPhaseBadge(phase);
  const isBusyPhase =
    phase === "grabbing" || phase === "bootstrapping" || phase === "tunneling";
  const isReady = phase === "ready";
  const idleMinutesLeft =
    typeof status?.idleRemainingSecs === "number"
      ? Math.max(0, Math.ceil(status.idleRemainingSecs / 60))
      : null;

  return (
    <div className="rounded-[9px] border border-[#D4BD95] bg-[#F8F1E2]/85 overflow-hidden">
      {/* Compact Header Strip */}
      <div className="flex flex-wrap items-center justify-between gap-2 px-3 py-2 bg-[#F1E4CD]/80 border-b border-[#DFCEA9]/75">
        <button
          type="button"
          onClick={() => setExpanded((v) => !v)}
          className="flex items-center gap-2 text-left cursor-pointer min-w-0"
        >
          <span className="text-[11px] text-[#7A5628]">{expanded ? "▾" : "▸"}</span>
          <span className="font-semibold text-[12px] text-[#2F231A]">
            ☁ Colab 云端抢卡与 ComfyUI 托管
          </span>
          <span
            className={`rounded-full border px-2 py-0.5 text-[10px] leading-none ${badge.cls}`}
          >
            {badge.label}
          </span>
          {status?.activeGpu && (
            <span className="rounded border border-[#C7AE82] bg-[#FAF4E8] px-1.5 py-0.5 text-[10px] font-mono text-[#5B4326]">
              {status.activeGpu}
              {status.comfyProbe?.vramTotalMb
                ? ` · ${Math.round(status.comfyProbe.vramTotalMb / 1024)}GB`
                : ""}
            </span>
          )}
          {isReady && idleMinutesLeft !== null && (
            <span className="text-[10px] text-[#7A6447]">
              闲置 {idleMinutesLeft}m 后自动停机
            </span>
          )}
        </button>

        <div className="flex items-center gap-1.5">
          {!isManagedSelected && (
            <GrimoireButton
              variant="parchment"
              size="xs"
              onClick={onUseManagedProvider}
              title={`将绘图供应商切换为托管 Colab（${MANAGED_COLAB_PROVIDER_ID} / ${MANAGED_COLAB_WORKFLOW_ID}）`}
            >
              切至 Colab 出图
            </GrimoireButton>
          )}
          {isBusyPhase ? (
            <GrimoireButton
              variant="parchment"
              size="xs"
              disabled={actionBusy}
              onClick={() => void handleCancelGrab()}
              className="!text-[#8E2A2A]"
            >
              取消抢卡
            </GrimoireButton>
          ) : isReady ? (
            <GrimoireButton
              variant="parchment"
              size="xs"
              disabled={actionBusy}
              onClick={() => void handleStopInstance({ stopRemoteVm: true })}
              className="!text-[#8E2A2A]"
            >
              停止释放 GPU
            </GrimoireButton>
          ) : (
            <GrimoireButton
              variant="seal"
              size="xs"
              disabled={actionBusy || loading || !config}
              onClick={() => void handleStartGrab()}
            >
              ✦ 一键抢 L4+ 卡
            </GrimoireButton>
          )}
        </div>
      </div>

      {expanded && config && (
        <div className="px-3 py-2.5 space-y-3 text-[11.5px] text-[#3B2E24]">
          {/* Active instance & SSH status banner */}
          {status && (
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-[7px] border border-[#DFCEA9] bg-[#FDF9F1] px-2.5 py-1.5 text-[11px]">
              <div className="space-y-0.5 min-w-0">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-mono text-[#5D4830]">{status.localUrl}</span>
                  <span className="text-[#846D4E]">
                    SSH 隧道组件：{status.sshAvailable ? "✓ 已就绪" : "✕ 未检测到 OpenSSH"}
                  </span>
                </div>
                {status.activeSession && (
                  <div className="text-[#4F3B24]">
                    当前会话：<span className="font-mono">{status.activeSession}</span>
                    {status.activeAccount ? `（${status.activeAccount}）` : ""}
                    {status.comfyProbe?.deviceName
                      ? ` · ${status.comfyProbe.deviceName}`
                      : ""}
                  </div>
                )}
                {status.lastError && (
                  <div className="text-[#8E2A2A]">最近错误：{status.lastError}</div>
                )}
              </div>
              {isReady && !isManagedSelected && (
                <GrimoireButton variant="seal" size="xs" onClick={onUseManagedProvider}>
                  立即用此 GPU 出图
                </GrimoireButton>
              )}
            </div>
          )}

          {/* 1. GPU Priority Queue Management */}
          <div className="space-y-1.5">
            <div className="flex items-center justify-between">
              <span className="font-semibold text-[#5A4225]">
                1. 抢卡优先级队列（同一档位先跨全部启用账号轮询，再升下一档）
              </span>
              <span className="text-[10.5px] text-[#846D4E]">
                顺序：{config.gpuPriority.join(" → ") || "未选任何卡"}
              </span>
            </div>

            <div className="flex flex-wrap gap-1.5">
              {config.gpuPriority.map((gpu, idx) => (
                <div
                  key={gpu}
                  title={GPU_TIER_META[gpu]?.hint ?? gpu}
                  className="inline-flex items-center gap-1 rounded-[6px] border border-[#C6A774] bg-[#FBF3E2] px-2 py-1 text-[11px] font-mono text-[#3A2816]"
                >
                  <span className="text-[10px] text-[#8E6F45]">#{idx + 1}</span>
                  <span className="font-semibold">{GPU_TIER_META[gpu]?.label ?? gpu}</span>
                  <button
                    type="button"
                    disabled={idx === 0}
                    onClick={() => moveGpuTier(gpu, -1)}
                    className="px-0.5 text-[#7A5E3B] hover:text-[#2F231A] disabled:opacity-30 cursor-pointer"
                    title="提高优先级"
                  >
                    ←
                  </button>
                  <button
                    type="button"
                    disabled={idx === config.gpuPriority.length - 1}
                    onClick={() => moveGpuTier(gpu, 1)}
                    className="px-0.5 text-[#7A5E3B] hover:text-[#2F231A] disabled:opacity-30 cursor-pointer"
                    title="降低优先级"
                  >
                    →
                  </button>
                  <button
                    type="button"
                    onClick={() => toggleGpuTier(gpu)}
                    className="px-0.5 text-[#9E3B49] hover:text-[#6E1A26] cursor-pointer"
                    title="从队列移除"
                  >
                    ✕
                  </button>
                </div>
              ))}
              {ALL_GPU_TIERS.filter((g) => !config.gpuPriority.includes(g)).map((gpu) => (
                <button
                  key={gpu}
                  type="button"
                  title={GPU_TIER_META[gpu]?.hint ?? gpu}
                  onClick={() => toggleGpuTier(gpu)}
                  className="inline-flex items-center gap-1 rounded-[6px] border border-dashed border-[#CDB996] bg-transparent px-2 py-1 text-[11px] font-mono text-[#7E6B53] hover:bg-[#F6ECDA] cursor-pointer"
                >
                  <span>+ {gpu}</span>
                </button>
              ))}
            </div>

            <div className="grid grid-cols-4 gap-2 pt-0.5">
              <label className="space-y-0.5">
                <span className="block text-[10px] text-[#7A6447]">单次等待超时(秒)</span>
                <input
                  type="number"
                  min={15}
                  max={180}
                  value={config.perAttemptTimeoutSecs}
                  onChange={(e) =>
                    updateConfig((prev) => ({
                      ...prev,
                      perAttemptTimeoutSecs: Math.max(15, Number(e.target.value) || 45),
                    }))
                  }
                  className="grimoire-ledger-input w-full !py-1 !text-[11px] font-mono"
                />
              </label>
              <label className="space-y-0.5">
                <span className="block text-[10px] text-[#7A6447]">最大轮询轮次</span>
                <input
                  type="number"
                  min={1}
                  max={20}
                  value={config.maxRounds}
                  onChange={(e) =>
                    updateConfig((prev) => ({
                      ...prev,
                      maxRounds: Math.max(1, Number(e.target.value) || 2),
                    }))
                  }
                  className="grimoire-ledger-input w-full !py-1 !text-[11px] font-mono"
                />
              </label>
              <label className="space-y-0.5">
                <span className="block text-[10px] text-[#7A6447]">轮次冷却(秒)</span>
                <input
                  type="number"
                  min={3}
                  max={120}
                  value={config.retryIntervalSecs}
                  onChange={(e) =>
                    updateConfig((prev) => ({
                      ...prev,
                      retryIntervalSecs: Math.max(3, Number(e.target.value) || 10),
                    }))
                  }
                  className="grimoire-ledger-input w-full !py-1 !text-[11px] font-mono"
                />
              </label>
              <div className="flex items-end pb-1">
                <label className="flex items-center gap-1.5 text-[11px] cursor-pointer select-none">
                  <GrimoireCheckbox
                    checked={config.autoGrabContinuously}
                    onChange={(checked) =>
                      updateConfig((prev) => ({ ...prev, autoGrabContinuously: checked }))
                    }
                  />
                  <span title="未抢到时持续循环重试，直到抢到卡或点击取消">持续重试</span>
                </label>
              </div>
            </div>
          </div>

          {/* 2. Multi-Account & Remote Sessions Inspector */}
          <div className="space-y-1.5 border-t border-[#E2D1B2] pt-2">
            <div className="flex items-center justify-between">
              <span className="font-semibold text-[#5A4225]">
                2. Colab 账号池与远程会话巡检
              </span>
              <GrimoireButton
                variant="parchment"
                size="xs"
                disabled={refreshingAccounts}
                onClick={() => void handleRefreshAccounts()}
              >
                {refreshingAccounts ? "巡检中…" : "↻ 刷新配额与运行会话"}
              </GrimoireButton>
            </div>

            <div className="space-y-1">
              {config.accounts.map((acc, idx) => {
                const usage = status?.accountUsages?.find(
                  (u) => u.command === acc.command || u.account === acc.name,
                );
                return (
                  <div
                    key={`${acc.command}-${idx}`}
                    className="rounded-[6px] border border-[#E1D0B0] bg-[#FDF9F1]/90 px-2 py-1.5 space-y-1"
                  >
                    <div className="flex items-center gap-2">
                      <GrimoireCheckbox
                        checked={acc.enabled}
                        onChange={(checked) => updateAccount(idx, { enabled: checked })}
                      />
                      <input
                        type="text"
                        value={acc.name}
                        onChange={(e) => updateAccount(idx, { name: e.target.value })}
                        className="grimoire-ledger-input flex-1 !py-0.5 !text-[11px]"
                        placeholder="账号别名"
                      />
                      <input
                        type="text"
                        value={acc.command}
                        onChange={(e) => updateAccount(idx, { command: e.target.value })}
                        className="grimoire-ledger-input w-28 !py-0.5 !text-[11px] font-mono"
                        placeholder="CLI 命令"
                      />
                      <button
                        type="button"
                        onClick={() => removeAccount(idx)}
                        className="text-[11px] text-[#9E3B49] hover:underline cursor-pointer px-1"
                      >
                        移除
                      </button>
                    </div>
                    {usage && (
                      <div className="pl-5 text-[10.5px] text-[#6E5B43] space-y-1">
                        <div>
                          {usage.available ? (
                            <span>{usage.usageSummary || "CLI 可用"}</span>
                          ) : (
                            <span className="text-[#9A3333]">
                              {usage.error || "未在 PATH 找到该 CLI"}
                            </span>
                          )}
                        </div>
                        {usage.activeSessions.length > 0 && (
                          <div className="flex flex-wrap gap-1.5">
                            {usage.activeSessions.map((sess) => (
                              <div
                                key={sess.name}
                                className="inline-flex items-center gap-1.5 rounded border border-[#CBB68F] bg-[#F5EBDA] px-1.5 py-0.5 text-[10px]"
                              >
                                <span className="font-mono text-[#3B2B18]">
                                  {sess.name}
                                  {sess.gpu ? ` (${sess.gpu})` : ""}
                                </span>
                                <button
                                  type="button"
                                  disabled={actionBusy}
                                  onClick={() =>
                                    void handleAttachRemoteSession(
                                      acc.command,
                                      acc.name,
                                      sess.name,
                                      sess.gpu,
                                    )
                                  }
                                  className="text-[#1F6A3B] hover:underline cursor-pointer"
                                >
                                  挂载
                                </button>
                                <button
                                  type="button"
                                  disabled={actionBusy}
                                  onClick={() =>
                                    void handleStopInstance({
                                      stopRemoteVm: true,
                                      command: acc.command,
                                      sessionName: sess.name,
                                    })
                                  }
                                  className="text-[#9E3B49] hover:underline cursor-pointer"
                                >
                                  停机
                                </button>
                              </div>
                            ))}
                          </div>
                        )}
                      </div>
                    )}
                  </div>
                );
              })}

              <div className="flex items-center gap-1.5 pt-0.5">
                <input
                  type="text"
                  value={newAccName}
                  onChange={(e) => setNewAccName(e.target.value)}
                  placeholder="新增账号名称（如 账号3）"
                  className="grimoire-ledger-input flex-1 !py-1 !text-[11px]"
                />
                <input
                  type="text"
                  value={newAccCmd}
                  onChange={(e) => setNewAccCmd(e.target.value)}
                  placeholder="CLI 命令（如 colab3）"
                  className="grimoire-ledger-input w-32 !py-1 !text-[11px] font-mono"
                />
                <GrimoireButton
                  variant="parchment"
                  size="xs"
                  disabled={!newAccCmd.trim()}
                  onClick={addAccount}
                >
                  + 添加账号
                </GrimoireButton>
              </div>
            </div>
          </div>

          {/* 3. Model Variant & Anti-Burn Settings */}
          <div className="space-y-1.5 border-t border-[#E2D1B2] pt-2">
            <div className="flex items-center justify-between">
              <span className="font-semibold text-[#5A4225]">
                3. 自动拉取的 Anima 模型与防烧额度保护
              </span>
              <button
                type="button"
                onClick={() => setShowAdvanced((v) => !v)}
                className="text-[10.5px] text-[#7A5628] hover:underline cursor-pointer"
              >
                {showAdvanced ? "收起高级参数" : "展开高级参数 (Drive缓存 / HF Token / 端口)"}
              </button>
            </div>

            <div className="grid grid-cols-[1fr_115px] gap-2">
              <select
                aria-label="Colab 自动拉取的 Anima 模型版本"
                value={config.animaVariant}
                onChange={(e) =>
                  updateConfig((prev) => ({ ...prev, animaVariant: e.target.value }))
                }
                className="grimoire-ledger-input w-full !py-1 !text-[11.5px]"
              >
                {ANIMA_VARIANTS.map((v) => (
                  <option key={v.file} value={v.file}>
                    {v.label}
                  </option>
                ))}
              </select>
              <label className="flex items-center gap-1 text-[10.5px] text-[#7A6447]">
                <span className="shrink-0">闲置停机</span>
                <input
                  type="number"
                  min={0}
                  max={240}
                  value={config.idleAutoStopMinutes}
                  onChange={(e) =>
                    updateConfig((prev) => ({
                      ...prev,
                      idleAutoStopMinutes: Math.max(0, Number(e.target.value) || 0),
                    }))
                  }
                  className="grimoire-ledger-input w-12 !py-1 !text-[11px] font-mono"
                  title="连续无绘图请求的分钟数，0 为不自动停机"
                />
                <span>分</span>
              </label>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
              <label className="flex items-center gap-1.5 text-[11px] cursor-pointer select-none">
                <GrimoireCheckbox
                  checked={config.stopVmOnAppExit}
                  onChange={(checked) =>
                    updateConfig((prev) => ({ ...prev, stopVmOnAppExit: checked }))
                  }
                />
                <span>关闭 Elaina 客户端时自动释放远程 Colab GPU（防忘记关机烧额度）</span>
              </label>

              <GrimoireButton
                variant={dirty ? "seal" : "parchment"}
                size="xs"
                disabled={saving}
                onClick={() => void handleSaveConfig(false)}
              >
                {saving ? "保存中…" : dirty ? "保存抢卡配置*" : "保存抢卡配置"}
              </GrimoireButton>
            </div>

            {showAdvanced && (
              <div className="grid grid-cols-2 gap-2 rounded-[7px] border border-[#DFCEA9] bg-[#FDF9F1]/80 p-2">
                <label className="space-y-0.5">
                  <span className="block text-[10px] text-[#7A6447]">远程会话名</span>
                  <input
                    type="text"
                    value={config.sessionName}
                    onChange={(e) =>
                      updateConfig((prev) => ({ ...prev, sessionName: e.target.value }))
                    }
                    className="grimoire-ledger-input w-full !py-1 !text-[11px] font-mono"
                  />
                </label>
                <label className="space-y-0.5">
                  <span className="block text-[10px] text-[#7A6447]">本地 SSH 转发端口</span>
                  <input
                    type="number"
                    min={1024}
                    max={65535}
                    value={config.localPort}
                    onChange={(e) =>
                      updateConfig((prev) => ({
                        ...prev,
                        localPort: Math.max(1024, Math.min(65535, Number(e.target.value) || 18188)),
                      }))
                    }
                    className="grimoire-ledger-input w-full !py-1 !text-[11px] font-mono"
                  />
                </label>
                <label className="space-y-0.5">
                  <span className="block text-[10px] text-[#7A6447]">
                    Google Drive 缓存目录（可选，如 /content/drive/MyDrive/AnimaCache）
                  </span>
                  <input
                    type="text"
                    value={config.driveCacheDir}
                    onChange={(e) =>
                      updateConfig((prev) => ({ ...prev, driveCacheDir: e.target.value }))
                    }
                    placeholder="留空则直接从 HuggingFace 高速拉取（约 5.2GB，~25秒）"
                    className="grimoire-ledger-input w-full !py-1 !text-[11px] font-mono"
                  />
                </label>
                <div className="space-y-1">
                  <div className="flex flex-wrap items-center justify-between gap-1">
                    <span className="text-[10px] text-[#7A6447]">
                      HuggingFace Token（可选，Anima 官方仓公开无需填写）
                    </span>
                    {status?.hasHfToken && (
                      <div className="inline-flex items-center gap-1.5">
                        <span className="rounded border border-[#9FD3B2] bg-[#E6F4EB] px-1.5 py-0.2 text-[9.5px] text-[#1F5E38]">
                          ✓ 已加密/独立保存 HF Token
                        </span>
                        <button
                          type="button"
                          disabled={saving}
                          onClick={() => void handleClearHfToken()}
                          className="text-[10px] text-[#9E3B49] hover:underline disabled:opacity-40 cursor-pointer"
                        >
                          清除 Token
                        </button>
                      </div>
                    )}
                  </div>
                  <input
                    type="password"
                    autoComplete="off"
                    value={hfTokenDraft}
                    onChange={(e) => {
                      setHfTokenDraft(e.target.value);
                      setDirty(true);
                    }}
                    placeholder={
                      status?.hasHfToken
                        ? "已安全保存；输入新 Token 可覆盖，留空保持不变"
                        : "hf_..."
                    }
                    className="grimoire-ledger-input w-full !py-1 !text-[11px] font-mono"
                  />
                </div>
              </div>
            )}
          </div>

          {/* 4. Live Attempt Ledger & Logs */}
          {(status?.attempts?.length || status?.logs?.length) ? (
            <div className="space-y-1.5 border-t border-[#E2D1B2] pt-2">
              <div className="flex items-center justify-between">
                <span className="font-semibold text-[#5A4225]">
                  4. 抢卡轨迹（共 {status?.attempts?.length ?? 0} 次尝试）
                </span>
                <button
                  type="button"
                  onClick={() => setShowLogs((v) => !v)}
                  className="text-[10.5px] text-[#7A5628] hover:underline cursor-pointer"
                >
                  {showLogs ? "隐藏运行日志" : `展开运行日志 (${status?.logs?.length ?? 0})`}
                </button>
              </div>

              {status && status.attempts.length > 0 && (
                <div className="max-h-28 overflow-y-auto rounded-[6px] border border-[#DFCEA9] bg-[#FDF9F1] text-[10.5px]">
                  <table className="w-full text-left border-collapse">
                    <thead className="bg-[#F2E7D3] text-[#6E593F] sticky top-0">
                      <tr>
                        <th className="px-2 py-1 font-medium">轮</th>
                        <th className="px-2 py-1 font-medium">账号</th>
                        <th className="px-2 py-1 font-medium">GPU</th>
                        <th className="px-2 py-1 font-medium">结果</th>
                        <th className="px-2 py-1 font-medium">说明</th>
                      </tr>
                    </thead>
                    <tbody>
                      {[...status.attempts].reverse().map((att, i) => {
                        const ob = formatOutcomeBadge(att.outcome);
                        return (
                          <tr
                            key={`${att.round}-${att.account}-${att.gpu}-${i}`}
                            className="border-t border-[#EDE1CA]"
                          >
                            <td className="px-2 py-1 font-mono">R{att.round}</td>
                            <td className="px-2 py-1">{att.account}</td>
                            <td className="px-2 py-1 font-mono">{att.gpu}</td>
                            <td className={`px-2 py-1 ${ob.cls}`}>{ob.label}</td>
                            <td className="px-2 py-1 text-[#6E5C45] truncate max-w-[210px]">
                              {att.detail}
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              )}

              {showLogs && status && status.logs.length > 0 && (
                <pre className="max-h-36 overflow-y-auto rounded-[6px] border border-[#D9C7A8] bg-[#241D17] p-2 text-[10px] leading-[1.45] font-mono text-[#EBDDC6] whitespace-pre-wrap break-all">
                  {status.logs.join("\n")}
                </pre>
              )}
            </div>
          ) : null}

          {feedback && <div className="text-[11px] text-[#5C4426]">{feedback}</div>}
        </div>
      )}
    </div>
  );
};
