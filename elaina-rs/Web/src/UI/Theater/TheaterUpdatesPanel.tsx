import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  theaterApi,
  type TheaterAssetBackupEntry,
  type TheaterAssetKind,
  type TheaterAssetSubscription,
  type TheaterAssetUpdateCheckResult,
  type TheaterCharacterCard,
  type TheaterDiscoveredUpdateSource,
  type TheaterPreset,
  type TheaterPresetMergePolicy,
  type TheaterUpdateSourceKind,
  type TheaterWorldbook,
} from "../../Service/theaterApi";
import { GrimoireButton } from "../Grimoire/GrimoireControls";
import { Select } from "../ui/select";

export interface TheaterUpdatesPanelProps {
  cards: TheaterCharacterCard[];
  worldbooks: TheaterWorldbook[];
  presets: TheaterPreset[];
  subscriptions: TheaterAssetSubscription[];
  onRefreshState: () => Promise<void>;
  onNotice: (msg: string) => void;
}

const ASSET_KIND_LABELS: Record<TheaterAssetKind, string> = {
  card: "角色卡",
  worldbook: "世界书",
  preset: "叙事预设",
  bundle: "组合卡包",
};

const SOURCE_KIND_LABELS: Record<TheaterUpdateSourceKind, string> = {
  manifest_json: "Manifest JSON",
  github_release: "GitHub Release",
  direct_url: "单文件直链",
  local_path: "本地路径/目录",
};

const AUTO_CHECK_STORAGE_KEY = "elaina_theater_updates_last_autocheck_ms";
const AUTO_CHECK_INTERVAL_MS = 6 * 60 * 60 * 1000;

function guessDiscoverySourceType(
  url: string,
): TheaterDiscoveredUpdateSource["sourceType"] {
  const lower = url.trim().toLowerCase().split(/[?#]/)[0];
  if (lower.endsWith(".json")) return "manifest_json";
  if (
    lower.includes("github.com/") &&
    (lower.includes("/releases") || lower.includes("api.github.com/repos/"))
  ) {
    return "github_release";
  }
  return "direct_url";
}

function isDiscoveredSourceSubscribed(
  item: Pick<TheaterDiscoveredUpdateSource, "assetKind" | "targetId" | "sourceUrl">,
  subscriptions: TheaterAssetSubscription[],
): boolean {
  const normUrl = item.sourceUrl.trim().toLowerCase();
  return subscriptions.some((s) => {
    const kindMatch =
      item.assetKind === "card"
        ? s.assetKind === "card" || s.assetKind === "bundle"
        : s.assetKind === "preset";
    if (kindMatch && s.targetId === item.targetId) return true;
    return Boolean(normUrl) && s.source.trim().toLowerCase() === normUrl;
  });
}

function buildSubscriptionForDiscovered(
  item: TheaterDiscoveredUpdateSource,
): TheaterAssetSubscription {
  const assetKind: TheaterAssetKind =
    item.assetKind === "preset"
      ? "preset"
      : item.sourceType === "manifest_json"
        ? "bundle"
        : "card";
  return {
    id: "",
    name: item.targetName,
    assetKind,
    targetId: item.targetId,
    linkedWorldbookIds: [],
    linkedPresetId: null,
    sourceKind: item.sourceType,
    source: item.sourceUrl.trim(),
    installedVersion: item.currentVersion || "",
    installedSha256: "",
    presetMergePolicy: "preserve_user_toggles",
    autoCheck: true,
    hasUpdate: false,
  };
}

function readLastAutoCheckMs(): number {
  try {
    const raw = window.localStorage.getItem(AUTO_CHECK_STORAGE_KEY);
    if (!raw) return 0;
    const parsed = Number(raw);
    return Number.isFinite(parsed) && parsed > 0 ? parsed : 0;
  } catch {
    return 0;
  }
}

function writeLastAutoCheckMs(ts: number): void {
  try {
    window.localStorage.setItem(AUTO_CHECK_STORAGE_KEY, String(ts));
  } catch {
    // ignore storage quota/privacy failures
  }
}

export const TheaterUpdatesPanel: React.FC<TheaterUpdatesPanelProps> = ({
  cards,
  worldbooks,
  presets,
  subscriptions,
  onRefreshState,
  onNotice,
}) => {
  const [creating, setCreating] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [checkingAll, setCheckingAll] = useState(false);
  const [discovering, setDiscovering] = useState(false);
  const [subscribingAll, setSubscribingAll] = useState(false);
  const [referenceOpen, setReferenceOpen] = useState(false);
  const [backendDiscovered, setBackendDiscovered] = useState<
    TheaterDiscoveredUpdateSource[]
  >([]);
  const [checkResults, setCheckResults] = useState<
    Record<string, TheaterAssetUpdateCheckResult>
  >({});
  const autoCheckTriggeredRef = useRef(false);
  const [openBackupSubId, setOpenBackupSubId] = useState<string | null>(null);
  const [backupsBySubId, setBackupsBySubId] = useState<
    Record<
      string,
      Array<{
        kind: TheaterAssetKind;
        targetId: string;
        targetName: string;
        entries: TheaterAssetBackupEntry[];
      }>
    >
  >({});
  const [selectedBundleKindsBySubId, setSelectedBundleKindsBySubId] = useState<
    Record<string, TheaterAssetKind[]>
  >({});

  // New subscription draft fields
  const [assetKind, setAssetKind] = useState<TheaterAssetKind>("card");
  const [targetId, setTargetId] = useState<string>("");
  const [sourceKind, setSourceKind] = useState<TheaterUpdateSourceKind>("manifest_json");
  const [source, setSource] = useState("");
  const [name, setName] = useState("");
  const [mirrorPrefix, setMirrorPrefix] = useState("");
  const [assetPattern, setAssetPattern] = useState("");
  const [presetMergePolicy, setPresetMergePolicy] =
    useState<TheaterPresetMergePolicy>("preserve_user_toggles");

  const customPresets = useMemo(
    () => presets.filter((p) => !p.builtin),
    [presets],
  );

  const targetOptions = useMemo(() => {
    if (assetKind === "worldbook") {
      return worldbooks.map((w) => ({ id: w.id, label: w.name }));
    }
    if (assetKind === "preset") {
      return customPresets.map((p) => ({ id: p.id, label: p.name }));
    }
    return cards.map((c) => ({
      id: c.id,
      label: c.characterVersion ? `${c.name} (v${c.characterVersion})` : c.name,
    }));
  }, [assetKind, cards, worldbooks, customPresets]);

  const effectiveTargetId = useMemo(() => {
    if (targetOptions.some((o) => o.id === targetId)) return targetId;
    return targetOptions[0]?.id ?? "";
  }, [targetId, targetOptions]);

  const refreshDiscovery = useCallback(async () => {
    setDiscovering(true);
    try {
      const res = await theaterApi.discoverUpdateSources();
      setBackendDiscovered(Array.isArray(res?.items) ? res.items : []);
    } catch {
      // Graceful fallback: client-side `cards` + `presets` `sourceUpdateUrl` scan remains active below.
      setBackendDiscovered([]);
    } finally {
      setDiscovering(false);
    }
  }, []);

  useEffect(() => {
    void refreshDiscovery();
  }, [refreshDiscovery, cards.length, presets.length, subscriptions.length]);

  const discoveredSources = useMemo<TheaterDiscoveredUpdateSource[]>(() => {
    const merged: TheaterDiscoveredUpdateSource[] = [];
    const seen = new Set<string>();
    const makeKey = (assetKind: string, targetId: string, sourceUrl: string) =>
      `${assetKind}:${targetId}:${sourceUrl.trim().toLowerCase()}`;

    for (const item of backendDiscovered) {
      if (!item?.sourceUrl?.trim()) continue;
      const key = makeKey(item.assetKind, item.targetId, item.sourceUrl);
      if (seen.has(key)) continue;
      seen.add(key);
      merged.push({
        ...item,
        alreadySubscribed:
          item.alreadySubscribed ||
          isDiscoveredSourceSubscribed(item, subscriptions),
      });
    }

    // Client-side fallback & supplement for any card/preset declaring `sourceUpdateUrl`.
    for (const card of cards) {
      const url = card.sourceUpdateUrl?.trim();
      if (!url) continue;
      const key = makeKey("card", card.id, url);
      if (seen.has(key)) continue;
      seen.add(key);
      const item: TheaterDiscoveredUpdateSource = {
        assetKind: "card",
        targetId: card.id,
        targetName: card.name,
        currentVersion: card.characterVersion ?? "",
        discoveryKind: "direct",
        sourceType: guessDiscoverySourceType(url),
        sourceUrl: url,
        label: "卡片声明更新地址",
        alreadySubscribed: false,
      };
      item.alreadySubscribed = isDiscoveredSourceSubscribed(item, subscriptions);
      merged.push(item);
    }

    for (const preset of customPresets) {
      const url = preset.sourceUpdateUrl?.trim();
      if (!url) continue;
      const key = makeKey("preset", preset.id, url);
      if (seen.has(key)) continue;
      seen.add(key);
      const item: TheaterDiscoveredUpdateSource = {
        assetKind: "preset",
        targetId: preset.id,
        targetName: preset.name,
        currentVersion: preset.version ?? "",
        discoveryKind: "direct",
        sourceType: guessDiscoverySourceType(url),
        sourceUrl: url,
        label: "预设内置更新源",
        alreadySubscribed: false,
      };
      item.alreadySubscribed = isDiscoveredSourceSubscribed(item, subscriptions);
      merged.push(item);
    }

    return merged;
  }, [backendDiscovered, cards, customPresets, subscriptions]);

  const directSources = useMemo(
    () => discoveredSources.filter((item) => item.discoveryKind === "direct"),
    [discoveredSources],
  );

  const directUnsubscribedSources = useMemo(
    () => directSources.filter((item) => !item.alreadySubscribed),
    [directSources],
  );

  const directSubscribedCount = directSources.length - directUnsubscribedSources.length;

  const referenceSources = useMemo(
    () => discoveredSources.filter((item) => item.discoveryKind === "reference"),
    [discoveredSources],
  );

  const applyCheckResultsToState = useCallback(
    (list: TheaterAssetUpdateCheckResult[]) => {
      setCheckResults((prev) => {
        const next = { ...prev };
        for (const item of list) {
          next[item.subscriptionId] = item;
        }
        return next;
      });
      setSelectedBundleKindsBySubId((prev) => {
        const next = { ...prev };
        for (const item of list) {
          if (item.assetKind === "bundle" && item.bundleItems?.length > 0) {
            const kinds = Array.from(
              new Set(
                item.bundleItems
                  .filter((b) => b.selected !== false)
                  .map((b) => b.kind),
              ),
            );
            next[item.subscriptionId] = kinds;
          }
        }
        return next;
      });
    },
    [],
  );

  // Silent throttled background autoCheck on mount (6h localStorage throttle; never auto-applies).
  useEffect(() => {
    if (autoCheckTriggeredRef.current) return;
    if (!subscriptions.some((s) => s.autoCheck)) return;
    const now = Date.now();
    const lastMs = readLastAutoCheckMs();
    autoCheckTriggeredRef.current = true;
    if (now - lastMs < AUTO_CHECK_INTERVAL_MS) return;

    writeLastAutoCheckMs(now);
    let cancelled = false;
    void (async () => {
      try {
        const list = await theaterApi.checkSubscriptions();
        if (cancelled) return;
        applyCheckResultsToState(list);
        await onRefreshState();
        if (cancelled) return;
        const updatedCount = list.filter((r) => r.hasUpdate).length;
        if (updatedCount > 0) {
          onNotice(
            `后台自动检查发现 ${updatedCount} 项藏书阁资产有新版本（仅提示，需手动点击「应用更新」）`,
          );
        }
      } catch {
        // Silent background check: ignore transient offline errors without disturbing the user.
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [subscriptions, applyCheckResultsToState, onRefreshState, onNotice]);

  const handleSaveNew = async () => {
    if (!effectiveTargetId || !source.trim()) {
      onNotice("请选择本地关联资产并填写更新源地址/仓库/路径");
      return;
    }
    setBusyId("__new__");
    try {
      await theaterApi.saveSubscription({
        id: "",
        name: name.trim(),
        assetKind,
        targetId: effectiveTargetId,
        linkedWorldbookIds: [],
        linkedPresetId: null,
        sourceKind,
        source: source.trim(),
        mirrorPrefix: mirrorPrefix.trim() || null,
        assetPattern: assetPattern.trim() || null,
        installedVersion: "",
        installedSha256: "",
        presetMergePolicy,
        autoCheck: true,
        hasUpdate: false,
      });
      await onRefreshState();
      await refreshDiscovery();
      setCreating(false);
      setName("");
      setSource("");
      setAssetPattern("");
      onNotice("已保存更新订阅");
    } catch (err) {
      onNotice(`保存订阅失败：${String(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  const handleSubscribeDiscovered = async (item: TheaterDiscoveredUpdateSource) => {
    const busyKey = `${item.assetKind}:${item.targetId}`;
    setBusyId(busyKey);
    try {
      await theaterApi.saveSubscription(buildSubscriptionForDiscovered(item));
      await onRefreshState();
      await refreshDiscovery();
      onNotice(`已为「${item.targetName}」挂载自动更新订阅`);
    } catch (err) {
      onNotice(`挂载失败：${String(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  const handleSubscribeAllDirect = async () => {
    if (directUnsubscribedSources.length === 0) return;
    setSubscribingAll(true);
    let okCount = 0;
    let failCount = 0;
    try {
      for (const item of directUnsubscribedSources) {
        try {
          await theaterApi.saveSubscription(buildSubscriptionForDiscovered(item));
          okCount += 1;
        } catch {
          failCount += 1;
        }
      }
      await onRefreshState();
      await refreshDiscovery();
      onNotice(
        `已完成批量订阅：成功 ${okCount} 项${failCount > 0 ? `，失败 ${failCount} 项` : ""}`,
      );
    } finally {
      setSubscribingAll(false);
    }
  };

  const handleOpenLocalSyncWizard = () => {
    setSourceKind("local_path");
    setCreating(true);
  };

  const handleCopyUrl = async (url: string) => {
    try {
      await navigator.clipboard?.writeText(url);
      onNotice("已复制参考地址到剪贴板");
    } catch {
      onNotice(`请手动复制：${url}`);
    }
  };

  const handleCheck = async (subId?: string) => {
    if (subId) setBusyId(subId);
    else setCheckingAll(true);
    try {
      const list = await theaterApi.checkSubscriptions(subId);
      if (!subId) {
        writeLastAutoCheckMs(Date.now());
      }
      applyCheckResultsToState(list);
      await onRefreshState();
      const updatedCount = list.filter((r) => r.hasUpdate).length;
      const errCount = list.filter((r) => Boolean(r.error)).length;
      if (subId) {
        const one = list[0];
        if (one?.error) onNotice(`检查失败：${one.error}`);
        else if (one?.hasUpdate) onNotice(`发现新版本：${one.latestVersion}`);
        else onNotice("当前已是最新版本");
      } else {
        onNotice(
          `检查完成：${updatedCount} 项有新版本${errCount > 0 ? `，${errCount} 项检查异常` : ""}`,
        );
      }
    } catch (err) {
      onNotice(`检查更新失败：${String(err)}`);
    } finally {
      setBusyId(null);
      setCheckingAll(false);
    }
  };

  const resolveBackupTargets = (
    sub: TheaterAssetSubscription,
  ): Array<{ kind: TheaterAssetKind; targetId: string; targetName: string }> => {
    if (sub.assetKind !== "bundle") {
      const targetName =
        sub.assetKind === "worldbook"
          ? (worldbooks.find((w) => w.id === sub.targetId)?.name ?? sub.name)
          : sub.assetKind === "preset"
            ? (presets.find((p) => p.id === sub.targetId)?.name ?? sub.name)
            : (cards.find((c) => c.id === sub.targetId)?.name ?? sub.name);
      return [{ kind: sub.assetKind, targetId: sub.targetId, targetName }];
    }

    const targets: Array<{
      kind: TheaterAssetKind;
      targetId: string;
      targetName: string;
    }> = [];
    if (sub.targetId) {
      const card = cards.find((c) => c.id === sub.targetId);
      targets.push({
        kind: "card",
        targetId: sub.targetId,
        targetName: card?.name ?? sub.name,
      });
    }

    const seenWbIds = new Set<string>();
    for (const wbId of sub.linkedWorldbookIds ?? []) {
      if (!wbId || seenWbIds.has(wbId)) continue;
      seenWbIds.add(wbId);
      const wb = worldbooks.find((w) => w.id === wbId);
      targets.push({
        kind: "worldbook",
        targetId: wbId,
        targetName: wb?.name ?? wbId,
      });
    }

    const targetCard = cards.find((c) => c.id === sub.targetId);
    for (const linkedName of targetCard?.linkedWorldbooks ?? []) {
      const norm = linkedName.trim().replace(/\.json$/i, "").toLowerCase();
      if (!norm) continue;
      const wb = worldbooks.find(
        (w) => w.name.trim().replace(/\.json$/i, "").toLowerCase() === norm,
      );
      if (wb && !seenWbIds.has(wb.id)) {
        seenWbIds.add(wb.id);
        targets.push({
          kind: "worldbook",
          targetId: wb.id,
          targetName: wb.name,
        });
      }
    }

    if (sub.linkedPresetId) {
      const preset = presets.find((p) => p.id === sub.linkedPresetId);
      targets.push({
        kind: "preset",
        targetId: sub.linkedPresetId,
        targetName: preset?.name ?? sub.linkedPresetId,
      });
    }

    return targets;
  };

  const loadBackupsForSub = async (sub: TheaterAssetSubscription) => {
    const targets = resolveBackupTargets(sub);
    const groups = await Promise.all(
      targets.map(async (t) => {
        const entries = await theaterApi.listAssetBackups(t.kind, t.targetId);
        return {
          kind: t.kind,
          targetId: t.targetId,
          targetName: t.targetName,
          entries,
        };
      }),
    );
    setBackupsBySubId((prev) => ({ ...prev, [sub.id]: groups }));
  };

  const handleApply = async (sub: TheaterAssetSubscription) => {
    const check = checkResults[sub.id];
    const selectedKinds =
      sub.assetKind === "bundle" && check?.bundleItems?.length
        ? selectedBundleKindsBySubId[sub.id]
        : undefined;
    if (selectedKinds && selectedKinds.length === 0) {
      onNotice("请至少勾选一项组合卡包子资产后再应用更新");
      return;
    }
    setBusyId(sub.id);
    try {
      const res = await theaterApi.applySubscription(sub.id, {
        ...(selectedKinds ? { selectedKinds } : {}),
        mergePolicy: sub.presetMergePolicy,
      });
      await onRefreshState();
      setCheckResults((prev) => {
        const next = { ...prev };
        delete next[sub.id];
        return next;
      });
      if (openBackupSubId === sub.id) {
        await loadBackupsForSub(res.subscription ?? sub);
      }
      const summary = res.appliedSummary?.join("；") || "已完成原位升级";
      onNotice(`更新成功（已自动备份旧版）：${summary}`);
    } catch (err) {
      onNotice(`应用更新失败：${String(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  const handleToggleBackups = async (sub: TheaterAssetSubscription) => {
    if (openBackupSubId === sub.id) {
      setOpenBackupSubId(null);
      return;
    }
    setOpenBackupSubId(sub.id);
    try {
      await loadBackupsForSub(sub);
    } catch (err) {
      onNotice(`读取备份列表失败：${String(err)}`);
    }
  };

  const handleRollback = async (
    sub: TheaterAssetSubscription,
    backup: TheaterAssetBackupEntry,
  ) => {
    setBusyId(sub.id);
    try {
      await theaterApi.rollbackAsset(backup.assetKind, backup.targetId, backup.backupId);
      await onRefreshState();
      await loadBackupsForSub(sub);
      onNotice(`已回滚至备份「${backup.label}」（${backup.version || backup.createdAt.slice(0, 16)}）`);
    } catch (err) {
      onNotice(`回滚失败：${String(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  const handleDelete = async (sub: TheaterAssetSubscription) => {
    setBusyId(sub.id);
    try {
      await theaterApi.deleteSubscription(sub.id);
      await onRefreshState();
      await refreshDiscovery();
      onNotice(`已移除订阅「${sub.name}」`);
    } catch (err) {
      onNotice(`删除订阅失败：${String(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3.5">
      {/* Header action strip */}
      <div className="flex flex-wrap items-center justify-between gap-2.5 rounded-[8px] border border-[#DFCEAE] bg-[#FAF3E6] p-3.5">
        <div className="space-y-0.5">
          <div className="text-[13.5px] font-semibold text-[#2E2317]">
            藏书阁原生更新中心（原位升级 · 保留存档 · 自动备份回滚）
          </div>
          <div className="text-[12px] text-[#78654C]">
            支持组合卡包 Manifest JSON、GitHub Release、单文件直链与本地同步目录；绝不破坏已有会话、语音绑定或个人开关。
          </div>
        </div>
        <div className="flex items-center gap-2">
          <GrimoireButton
            variant="parchment"
            size="sm"
            disabled={checkingAll || subscriptions.length === 0}
            onClick={() => void handleCheck()}
          >
            {checkingAll ? "检查中…" : "↻ 检查全部更新"}
          </GrimoireButton>
          <GrimoireButton
            variant="seal"
            size="sm"
            onClick={() => setCreating((v) => !v)}
          >
            {creating ? "收起表单" : "+ 新建更新订阅"}
          </GrimoireButton>
        </div>
      </div>

      {/* Section 1: Direct auto-updatable sources + local folder sync hint */}
      <div className="rounded-[8px] border border-[#D4B98C] bg-[#FDF7E8] p-3.5 space-y-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-[13px] font-semibold text-[#5E3F1C]">
              ✦ 发现可挂载自动更新
            </span>
            {directUnsubscribedSources.length > 0 ? (
              <span className="rounded bg-[#EFE0C2] px-2 py-0.5 text-[12px] font-medium text-[#6B4A23]">
                {directUnsubscribedSources.length} 项待挂载
              </span>
            ) : directSubscribedCount > 0 ? (
              <span className="rounded bg-[#E6EFE2] px-2 py-0.5 text-[12px] text-[#3B6435]">
                已全部挂载（{directSubscribedCount} 项）
              </span>
            ) : (
              <span className="text-[12px] text-[#836C4E]">
                {discovering ? "正在扫描本地卡片与预设…" : "当前卡片/预设中暂无未挂载的远端直连更新源"}
              </span>
            )}
          </div>
          <div className="flex items-center gap-1.5">
            <GrimoireButton
              variant="subtle"
              size="xs"
              disabled={discovering || subscribingAll}
              onClick={() => void refreshDiscovery()}
            >
              {discovering ? "扫描中…" : "↻ 重新扫描"}
            </GrimoireButton>
            {directUnsubscribedSources.length > 0 && (
              <GrimoireButton
                variant="seal"
                size="xs"
                disabled={subscribingAll || busyId !== null}
                onClick={() => void handleSubscribeAllDirect()}
              >
                {subscribingAll
                  ? "订阅中…"
                  : `全部一键订阅 (${directUnsubscribedSources.length})`}
              </GrimoireButton>
            )}
          </div>
        </div>

        {directUnsubscribedSources.length > 0 && (
          <div className="space-y-2 pt-0.5">
            {directUnsubscribedSources.map((item) => {
              const rowKey = `${item.assetKind}:${item.targetId}:${item.sourceUrl}`;
              const busyKey = `${item.assetKind}:${item.targetId}`;
              return (
                <div
                  key={rowKey}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-[7px] border border-[#E6D3B1] bg-[#FFFBF2] px-3 py-2 text-[12.5px]"
                >
                  <div className="min-w-0 flex-1 space-y-0.5">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="rounded bg-[#EFE3CC] px-2 py-0.5 text-[12px] text-[#5F4B34]">
                        {ASSET_KIND_LABELS[item.assetKind]}
                      </span>
                      <span className="text-[13px] font-medium text-[#2E2317]">
                        {item.targetName}
                      </span>
                      {item.currentVersion && (
                        <span className="font-mono text-[12px] text-[#7D6A50]">
                          v{item.currentVersion}
                        </span>
                      )}
                      <span className="rounded border border-[#D9C6A4] px-2 py-0.5 text-[12px] text-[#6E5A42]">
                        {SOURCE_KIND_LABELS[item.sourceType]}
                      </span>
                      {item.label && (
                        <span className="text-[12px] text-[#7C664A]">
                          · {item.label}
                        </span>
                      )}
                    </div>
                    <div className="truncate font-mono text-[12px] text-[#836C4E]">
                      {item.sourceUrl}
                    </div>
                  </div>
                  <GrimoireButton
                    variant="parchment"
                    size="xs"
                    disabled={subscribingAll || busyId === busyKey}
                    onClick={() => void handleSubscribeDiscovered(item)}
                  >
                    {busyId === busyKey ? "挂载中…" : "一键挂载自动更新"}
                  </GrimoireButton>
                </div>
              );
            })}
          </div>
        )}

        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#E6D5B6] pt-2.5 text-[12px] text-[#776246]">
          <div className="min-w-0 flex-1">
            <span className="font-medium text-[#5A4326]">本地目录同步：</span>
            社区卡包、网盘/云盘同步目录里的 PNG/JSON 更新可通过「本地路径/目录」绑定，按文件名关键字自动匹配并保留存档与备份。
          </div>
          <GrimoireButton
            variant="subtle"
            size="xs"
            onClick={handleOpenLocalSyncWizard}
          >
            配置本地目录同步
          </GrimoireButton>
        </div>
      </div>

      {/* Section 2: Collapsible read-only reference pages / remote component repos */}
      {referenceSources.length > 0 && (
        <div className="rounded-[8px] border border-[#DDD0B8] bg-[#F8F3E8] p-3.5 text-[12.5px]">
          <button
            type="button"
            onClick={() => setReferenceOpen((v) => !v)}
            className="flex w-full cursor-pointer flex-wrap items-center justify-between gap-2 text-left"
          >
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-[12px] text-[#7A664C]">
                {referenceOpen ? "▾" : "▸"}
              </span>
              <span className="text-[13px] font-medium text-[#463623]">
                参考主页 / 远端组件源（{referenceSources.length} 项）
              </span>
              <span className="rounded border border-[#D4C3A3] bg-[#F1E8D6] px-2 py-0.5 text-[12px] text-[#6E5A42]">
                仅作参考 · 不会覆盖原卡
              </span>
            </div>
            <span className="text-[12px] text-[#846F53]">
              {referenceOpen ? "收起列表" : "展开查看"}
            </span>
          </button>

          {referenceOpen && (
            <div className="mt-2.5 space-y-2 border-t border-[#E6DAC4] pt-2.5">
              <div className="text-[12px] text-[#7E6B52]">
                以下条目为作者发布页或脚本伴生组件仓库（不含整卡/整预设可覆盖包），仅提供只读溯源查看，不会创建覆盖订阅。
              </div>
              {referenceSources.map((item) => {
                const isHttp = /^https?:\/\//i.test(item.sourceUrl.trim());
                return (
                  <div
                    key={`ref:${item.assetKind}:${item.targetId}:${item.sourceUrl}`}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-[7px] border border-[#E5D8C1] bg-[#FCF9F2] px-3 py-2"
                  >
                    <div className="min-w-0 flex-1 space-y-0.5">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="rounded bg-[#ECE1CD] px-2 py-0.5 text-[12px] text-[#5F4B34]">
                          {ASSET_KIND_LABELS[item.assetKind]}
                        </span>
                        <span className="text-[13px] font-medium text-[#372A1C]">
                          {item.targetName}
                        </span>
                        {item.currentVersion && (
                          <span className="font-mono text-[12px] text-[#7D6A50]">
                            v{item.currentVersion}
                          </span>
                        )}
                        {item.label && (
                          <span className="text-[12px] text-[#7B664B]">
                            · {item.label}
                          </span>
                        )}
                      </div>
                      <div className="truncate font-mono text-[12px] text-[#846F53]">
                        {item.sourceUrl}
                      </div>
                    </div>
                    <div className="flex items-center gap-1.5">
                      <GrimoireButton
                        variant="parchment"
                        size="xs"
                        onClick={() => void handleCopyUrl(item.sourceUrl)}
                      >
                        复制链接
                      </GrimoireButton>
                      {isHttp && (
                        <a
                          href={item.sourceUrl}
                          target="_blank"
                          rel="noopener noreferrer"
                          className="grimoire-lace-btn grimoire-lace-btn--parchment grimoire-lace-btn--xs inline-flex items-center no-underline"
                        >
                          <span className="grimoire-lace-label">查看主页</span>
                        </a>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {/* Create subscription form */}
      {creating && (
        <div className="rounded-[8px] border border-[#D7C19A] bg-[#FCF7ED] p-3.5 space-y-3 text-[12.5px]">
          <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
            <div className="space-y-1">
              <div className="text-[12.5px] font-medium text-[#6B583F]">资产类型</div>
              <Select
                tone="auto"
                size="sm"
                aria-label="资产类型"
                value={assetKind}
                onChange={(val) => setAssetKind(val as TheaterAssetKind)}
                options={[
                  { value: "card", label: "角色卡（单卡原位更新）" },
                  { value: "worldbook", label: "世界书（单本原位更新）" },
                  { value: "preset", label: "叙事预设（保留/覆盖开关）" },
                  { value: "bundle", label: "组合卡包（卡 + 世界书 + 预设）" },
                ]}
              />
            </div>
            <div className="space-y-1">
              <div className="text-[12.5px] font-medium text-[#6B583F]">关联本地目标</div>
              <Select
                tone="auto"
                size="sm"
                aria-label="关联本地目标"
                value={effectiveTargetId}
                onChange={(val) => setTargetId(val)}
                options={
                  targetOptions.length === 0
                    ? [{ value: "", label: "（当前无可绑定目标，请先导入）" }]
                    : targetOptions.map((o) => ({ value: o.id, label: o.label }))
                }
              />
            </div>
            <div className="space-y-1">
              <div className="text-[12.5px] font-medium text-[#6B583F]">更新源类型</div>
              <Select
                tone="auto"
                size="sm"
                aria-label="更新源类型"
                value={sourceKind}
                onChange={(val) => setSourceKind(val as TheaterUpdateSourceKind)}
                options={[
                  { value: "manifest_json", label: "Manifest JSON（推荐全家桶）" },
                  { value: "github_release", label: "GitHub Release（owner/repo）" },
                  { value: "direct_url", label: "单文件直链 URL（ETag / SHA256）" },
                  { value: "local_path", label: "本地文件或同步目录（离线热更新）" },
                ]}
              />
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <label className="space-y-1">
              <div className="text-[12.5px] font-medium text-[#6B583F]">
                {sourceKind === "github_release"
                  ? "GitHub 仓库（owner/repo 或完整链接）"
                  : sourceKind === "local_path"
                    ? "本地文件路径或同步目录路径"
                    : "远端更新地址（https://...）"}
              </div>
              <input
                type="text"
                value={source}
                onChange={(e) => setSource(e.target.value)}
                placeholder={
                  sourceKind === "github_release"
                    ? "例如：author/my-card-repo"
                    : sourceKind === "local_path"
                      ? "例如：D:\\Sync\\Cards\\heroine.png 或目录路径"
                      : "https://raw.githubusercontent.com/.../update.json"
                }
                className="grimoire-ledger-input w-full rounded border border-[#D5C19D] bg-white px-2.5 py-1.5 font-mono text-[12.5px] text-[#2E2317]"
              />
            </label>
            <label className="space-y-1">
              <div className="text-[12.5px] font-medium text-[#6B583F]">订阅备注名（可选，留空沿用资产名）</div>
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="例如：蛊真人全家桶更新源"
                className="grimoire-ledger-input w-full rounded border border-[#D5C19D] bg-white px-2.5 py-1.5 text-[12.5px] text-[#2E2317]"
              />
            </label>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
            <label className="space-y-1">
              <div className="text-[12.5px] font-medium text-[#6B583F]">加速镜像前缀（可选）</div>
              <input
                type="text"
                value={mirrorPrefix}
                onChange={(e) => setMirrorPrefix(e.target.value)}
                placeholder="例如：https://ghfast.top/"
                className="grimoire-ledger-input w-full rounded border border-[#D5C19D] bg-white px-2.5 py-1.5 font-mono text-[12.5px] text-[#2E2317]"
              />
            </label>
            <label className="space-y-1">
              <div className="text-[12.5px] font-medium text-[#6B583F]">文件名关键字过滤（可选）</div>
              <input
                type="text"
                value={assetPattern}
                onChange={(e) => setAssetPattern(e.target.value)}
                placeholder="多文件 Release/目录时过滤"
                className="grimoire-ledger-input w-full rounded border border-[#D5C19D] bg-white px-2.5 py-1.5 text-[12.5px] text-[#2E2317]"
              />
            </label>
            <div className="space-y-1">
              <div className="text-[12.5px] font-medium text-[#6B583F]">预设更新合并策略</div>
              <Select
                tone="auto"
                size="sm"
                aria-label="预设更新合并策略"
                value={presetMergePolicy}
                onChange={(val) =>
                  setPresetMergePolicy(val as TheaterPresetMergePolicy)
                }
                options={[
                  { value: "preserve_user_toggles", label: "保留我的开关与采样参数（推荐）" },
                  { value: "replace_all", label: "按新版全量重置开关与采样" },
                ]}
              />
            </div>
          </div>

          <div className="flex justify-end gap-2">
            <GrimoireButton
              variant="subtle"
              size="sm"
              onClick={() => setCreating(false)}
            >
              取消
            </GrimoireButton>
            <GrimoireButton
              variant="seal"
              size="sm"
              disabled={busyId === "__new__" || !effectiveTargetId}
              onClick={() => void handleSaveNew()}
            >
              {busyId === "__new__" ? "保存中…" : "保存订阅"}
            </GrimoireButton>
          </div>
        </div>
      )}

      {/* Subscription cards */}
      {subscriptions.length === 0 ? (
        <div className="flex flex-1 flex-col items-center justify-center rounded-[8px] border border-dashed border-[#D8C5A2] bg-[#FAF4E8]/60 p-10 text-center text-[#7A6850] space-y-2">
          <div className="text-[13.5px] font-semibold text-[#3E2E1E]">
            尚未绑定任何自动更新订阅
          </div>
          <p className="max-w-[480px] text-[12.5px] leading-relaxed">
            点击右上角「+ 新建更新订阅」，可把常用角色卡、世界书或预设绑定到作者的 Manifest JSON、GitHub Release、直链或本地网盘同步目录；更新时始终保留原 ID、历史存档与个人设置，并自动生成可一键回滚的快照。
          </p>
        </div>
      ) : (
        <div className="space-y-2.5">
          {subscriptions.map((sub) => {
            const check = checkResults[sub.id];
            const isBusy = busyId === sub.id;
            const backupGroups = backupsBySubId[sub.id] ?? [];
            const totalBackupsCount = backupGroups.reduce(
              (acc, g) => acc + g.entries.length,
              0,
            );
            const showBackups = openBackupSubId === sub.id;
            const selectedBundleKinds =
              selectedBundleKindsBySubId[sub.id] ??
              Array.from(
                new Set(
                  (check?.bundleItems ?? [])
                    .filter((b) => b.selected !== false)
                    .map((b) => b.kind),
                ),
              );
            return (
              <div
                key={sub.id}
                className="rounded-[8px] border border-[#DFCEAE] bg-[#FAF4E8] p-3.5 space-y-2.5 text-[12.5px]"
              >
                <div className="flex flex-wrap items-start justify-between gap-2.5">
                  <div className="min-w-0 flex-1 space-y-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-[13.5px] font-semibold text-[#2C2117]">{sub.name}</span>
                      <span className="rounded bg-[#EFE3CC] px-2 py-0.5 text-[12px] text-[#5F4B34]">
                        {ASSET_KIND_LABELS[sub.assetKind]}
                      </span>
                      <span className="rounded border border-[#D9C6A4] px-2 py-0.5 text-[12px] text-[#6E5A42]">
                        {SOURCE_KIND_LABELS[sub.sourceKind]}
                      </span>
                      {sub.autoCheck && (
                        <span className="rounded bg-[#EAE3D2] px-2 py-0.5 text-[12px] text-[#665640]">
                          每 6h 自动检查
                        </span>
                      )}
                      {sub.hasUpdate ? (
                        <span className="rounded bg-[#8E3535] px-2 py-0.5 text-[12px] font-medium text-[#FCF6EA]">
                          有新版本 {sub.latestVersion ?? ""}
                        </span>
                      ) : (
                        <span className="text-[12px] text-[#7D6B54]">
                          当前 {sub.installedVersion || "未记录版本"}
                        </span>
                      )}
                    </div>
                    <div className="truncate font-mono text-[12px] text-[#7D6950]">
                      {sub.source}
                      {sub.mirrorPrefix ? `（镜像：${sub.mirrorPrefix}）` : ""}
                    </div>
                    {sub.lastError && (
                      <div className="text-[12px] text-[#9A3535]">
                        上次检查失败：{sub.lastError}
                      </div>
                    )}
                  </div>

                  <div className="flex flex-wrap items-center gap-1.5">
                    <GrimoireButton
                      variant="parchment"
                      size="xs"
                      disabled={isBusy}
                      onClick={() => void handleCheck(sub.id)}
                    >
                      {isBusy ? "处理中…" : "检查"}
                    </GrimoireButton>
                    <GrimoireButton
                      variant={sub.hasUpdate ? "seal" : "parchment"}
                      size="xs"
                      disabled={isBusy}
                      onClick={() => void handleApply(sub)}
                    >
                      {sub.hasUpdate ? "应用更新" : "强制同步"}
                    </GrimoireButton>
                    <GrimoireButton
                      variant="subtle"
                      size="xs"
                      disabled={isBusy}
                      onClick={() => void handleToggleBackups(sub)}
                    >
                      {showBackups ? "收起回滚" : "回滚历史"}
                    </GrimoireButton>
                    <GrimoireButton
                      variant="danger"
                      size="xs"
                      disabled={isBusy}
                      onClick={() => void handleDelete(sub)}
                    >
                      删除
                    </GrimoireButton>
                  </div>
                </div>

                {/* Live Diff preview after check */}
                {check &&
                  (check.summaryLines.length > 0 ||
                    check.changelog ||
                    (check.bundleItems && check.bundleItems.length > 0)) && (
                    <div className="rounded-[7px] border border-[#E4D4B5] bg-[#FDF9F0] p-3.5 space-y-2 text-[12.5px]">
                      {check.summaryLines.map((line, i) => (
                        <div key={i} className="text-[#453524]">
                          • {line}
                        </div>
                      ))}
                      {sub.assetKind === "bundle" && check.bundleItems?.length > 0 && (
                        <div className="mt-1 space-y-1.5 border-t border-[#ECE0C8] pt-2">
                          <div className="text-[12.5px] font-medium text-[#54412D]">
                            选择本次要更新的组合子资产：
                          </div>
                          <div className="flex flex-wrap gap-3">
                            {check.bundleItems.map((item, idx) => {
                              const checked = selectedBundleKinds.includes(item.kind);
                              return (
                                <label
                                  key={`${item.kind}-${item.name}-${idx}`}
                                  className="inline-flex cursor-pointer items-center gap-1.5 text-[12.5px] text-[#3E2F20]"
                                >
                                  <input
                                    type="checkbox"
                                    className="h-3.5 w-3.5 cursor-pointer accent-[#8E3535]"
                                    checked={checked}
                                    onChange={(e) => {
                                      const nextChecked = e.target.checked;
                                      setSelectedBundleKindsBySubId((prev) => {
                                        const cur = new Set(
                                          prev[sub.id] ?? selectedBundleKinds,
                                        );
                                        if (nextChecked) cur.add(item.kind);
                                        else cur.delete(item.kind);
                                        return { ...prev, [sub.id]: Array.from(cur) };
                                      });
                                    }}
                                  />
                                  <span className="rounded bg-[#EFE3CC] px-1.5 py-0.5 text-[12px] text-[#5F4B34]">
                                    {ASSET_KIND_LABELS[item.kind]}
                                  </span>
                                  <span>{item.name}</span>
                                </label>
                              );
                            })}
                          </div>
                        </div>
                      )}
                      {check.changelog && (
                        <div className="mt-1 whitespace-pre-wrap border-t border-[#ECE0C8] pt-2 text-[12px] leading-relaxed text-[#6B5942]">
                          {check.changelog}
                        </div>
                      )}
                    </div>
                  )}

                {/* Rollback backup history */}
                {showBackups && (
                  <div className="rounded-[7px] border border-[#DECBA8] bg-[#FBF6EB] p-3.5 space-y-2 text-[12.5px]">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-medium text-[#54412D]">
                        自动快照备份（每项资产最多保留 10 份）
                      </span>
                      {sub.assetKind === "bundle" && (
                        <span className="text-[12px] text-[#7D6A50]">
                          覆盖 {backupGroups.length} 项关联资产 · 共 {totalBackupsCount} 份快照
                        </span>
                      )}
                    </div>
                    {totalBackupsCount === 0 ? (
                      <div className="text-[12px] text-[#867259]">
                        暂无历史备份（首次应用更新时会自动创建）。
                      </div>
                    ) : (
                      backupGroups.map((group) => (
                        <div
                          key={`${group.kind}:${group.targetId}`}
                          className="space-y-1.5 border-t border-[#E6D6B8] pt-2 first:border-t-0 first:pt-0"
                        >
                          {sub.assetKind === "bundle" && (
                            <div className="flex items-center gap-1.5 text-[12.5px] font-medium text-[#4D3B26]">
                              <span className="rounded bg-[#EFE3CC] px-2 py-0.5 text-[12px] text-[#5F4B34]">
                                {ASSET_KIND_LABELS[group.kind]}
                              </span>
                              <span>{group.targetName}</span>
                              <span className="font-normal text-[#867259]">
                                ({group.entries.length} 份)
                              </span>
                            </div>
                          )}
                          {group.entries.length === 0 ? (
                            <div className="pl-1 text-[12px] text-[#8C785E]">
                              该子资产暂无快照备份
                            </div>
                          ) : (
                            group.entries.map((bak) => (
                              <div
                                key={`${group.kind}:${group.targetId}:${bak.backupId}`}
                                className="flex flex-wrap items-center justify-between gap-2 border-t border-[#ECE0C8]/75 pt-1.5"
                              >
                                <div className="text-[#3E2F20]">
                                  <span>{bak.label}</span>
                                  {bak.version && (
                                    <span className="ml-1.5 font-mono text-[12px] text-[#7D6A50]">
                                      ({bak.version})
                                    </span>
                                  )}
                                  <span className="ml-2 font-mono text-[12px] text-[#8C785E]">
                                    {bak.createdAt.replace("T", " ").slice(0, 19)}
                                  </span>
                                </div>
                                <GrimoireButton
                                  variant="parchment"
                                  size="xs"
                                  disabled={isBusy}
                                  onClick={() => void handleRollback(sub, bak)}
                                >
                                  恢复此版本
                                </GrimoireButton>
                              </div>
                            ))
                          )}
                        </div>
                      ))
                    )}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
};
