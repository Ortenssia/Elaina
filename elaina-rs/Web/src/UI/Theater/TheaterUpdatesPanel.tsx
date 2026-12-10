import React, { useMemo, useState } from "react";
import {
  theaterApi,
  type TheaterAssetBackupEntry,
  type TheaterAssetKind,
  type TheaterAssetSubscription,
  type TheaterAssetUpdateCheckResult,
  type TheaterCharacterCard,
  type TheaterPreset,
  type TheaterPresetMergePolicy,
  type TheaterUpdateSourceKind,
  type TheaterWorldbook,
} from "../../Service/theaterApi";
import { GrimoireButton } from "../Grimoire/GrimoireControls";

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
  const [checkResults, setCheckResults] = useState<
    Record<string, TheaterAssetUpdateCheckResult>
  >({});
  const [openBackupSubId, setOpenBackupSubId] = useState<string | null>(null);
  const [backupsBySubId, setBackupsBySubId] = useState<
    Record<string, TheaterAssetBackupEntry[]>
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

  const discoveredCardSources = useMemo(() => {
    return cards.filter(
      (c) =>
        Boolean(c.sourceUpdateUrl) &&
        !subscriptions.some(
          (s) =>
            (s.assetKind === "card" || s.assetKind === "bundle") &&
            s.targetId === c.id,
        ),
    );
  }, [cards, subscriptions]);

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

  const handleQuickSubscribeCard = async (card: TheaterCharacterCard) => {
    if (!card.sourceUpdateUrl) return;
    setBusyId(card.id);
    try {
      const url = card.sourceUpdateUrl.trim();
      const guessedKind: TheaterUpdateSourceKind = url.toLowerCase().endsWith(".json")
        ? "manifest_json"
        : "direct_url";
      await theaterApi.saveSubscription({
        id: "",
        name: card.name,
        assetKind: guessedKind === "manifest_json" ? "bundle" : "card",
        targetId: card.id,
        linkedWorldbookIds: [],
        linkedPresetId: null,
        sourceKind: guessedKind,
        source: url,
        installedVersion: card.characterVersion ?? "",
        installedSha256: "",
        presetMergePolicy: "preserve_user_toggles",
        autoCheck: true,
        hasUpdate: false,
      });
      await onRefreshState();
      onNotice(`已为「${card.name}」一键绑定检测到的更新源`);
    } catch (err) {
      onNotice(`绑定失败：${String(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  const handleCheck = async (subId?: string) => {
    if (subId) setBusyId(subId);
    else setCheckingAll(true);
    try {
      const list = await theaterApi.checkSubscriptions(subId);
      setCheckResults((prev) => {
        const next = { ...prev };
        for (const item of list) {
          next[item.subscriptionId] = item;
        }
        return next;
      });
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

  const handleApply = async (sub: TheaterAssetSubscription) => {
    setBusyId(sub.id);
    try {
      const res = await theaterApi.applySubscription(sub.id, {
        mergePolicy: sub.presetMergePolicy,
      });
      await onRefreshState();
      setCheckResults((prev) => {
        const next = { ...prev };
        delete next[sub.id];
        return next;
      });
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
    const kindForBackup: TheaterAssetKind =
      sub.assetKind === "bundle" ? "card" : sub.assetKind;
    try {
      const list = await theaterApi.listAssetBackups(kindForBackup, sub.targetId);
      setBackupsBySubId((prev) => ({ ...prev, [sub.id]: list }));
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
      const refreshed = await theaterApi.listAssetBackups(
        backup.assetKind,
        backup.targetId,
      );
      setBackupsBySubId((prev) => ({ ...prev, [sub.id]: refreshed }));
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
      onNotice(`已移除订阅「${sub.name}」`);
    } catch (err) {
      onNotice(`删除订阅失败：${String(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-1">
      {/* Header action strip */}
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-[8px] border border-[#DFCEAE] bg-[#FAF3E6] px-3.5 py-2.5">
        <div className="space-y-0.5">
          <div className="text-[13px] font-medium text-[#2E2317]">
            藏书阁原生更新中心（原位升级 · 保留存档 · 自动备份回滚）
          </div>
          <div className="text-[11px] text-[#78654C]">
            支持组合卡包 Manifest JSON、GitHub Release、单文件直链与本地同步目录；绝不破坏已有会话、语音绑定或个人开关。
          </div>
        </div>
        <div className="flex items-center gap-2">
          <GrimoireButton
            variant="parchment"
            size="xs"
            disabled={checkingAll || subscriptions.length === 0}
            onClick={() => void handleCheck()}
          >
            {checkingAll ? "检查中…" : "↻ 检查全部更新"}
          </GrimoireButton>
          <GrimoireButton
            variant="seal"
            size="xs"
            onClick={() => setCreating((v) => !v)}
          >
            {creating ? "收起表单" : "+ 新建更新订阅"}
          </GrimoireButton>
        </div>
      </div>

      {/* Auto-discovered card update sources */}
      {discoveredCardSources.length > 0 && (
        <div className="rounded-[8px] border border-[#D4B98C] bg-[#FDF7E8] px-3.5 py-2.5 space-y-2">
          <div className="text-[11.5px] font-medium text-[#6B4A23]">
            ✦ 检测到 {discoveredCardSources.length} 张角色卡内置了作者声明的更新地址
          </div>
          <div className="space-y-1.5">
            {discoveredCardSources.map((card) => (
              <div
                key={card.id}
                className="flex flex-wrap items-center justify-between gap-2 text-[11.5px]"
              >
                <div className="min-w-0 flex-1 truncate text-[#3E2E1D]">
                  <span className="font-medium">{card.name}</span>
                  <span className="ml-2 font-mono text-[10.5px] text-[#836C4E]">
                    {card.sourceUpdateUrl}
                  </span>
                </div>
                <GrimoireButton
                  variant="parchment"
                  size="xs"
                  disabled={busyId === card.id}
                  onClick={() => void handleQuickSubscribeCard(card)}
                >
                  一键订阅
                </GrimoireButton>
              </div>
            ))}
          </div>
        </div>
      )}

      {/* Create subscription form */}
      {creating && (
        <div className="rounded-[8px] border border-[#D7C19A] bg-[#FCF7ED] p-3.5 space-y-3 text-[12px]">
          <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
            <label className="space-y-1">
              <div className="text-[11px] text-[#6B583F]">资产类型</div>
              <select
                value={assetKind}
                onChange={(e) => setAssetKind(e.target.value as TheaterAssetKind)}
                className="w-full rounded border border-[#D5C19D] bg-white px-2.5 py-1.5 text-[12px] text-[#2E2317]"
              >
                <option value="card">角色卡（单卡原位更新）</option>
                <option value="worldbook">世界书（单本原位更新）</option>
                <option value="preset">叙事预设（保留/覆盖开关）</option>
                <option value="bundle">组合卡包（卡 + 世界书 + 预设）</option>
              </select>
            </label>
            <label className="space-y-1">
              <div className="text-[11px] text-[#6B583F]">关联本地目标</div>
              <select
                value={effectiveTargetId}
                onChange={(e) => setTargetId(e.target.value)}
                className="w-full rounded border border-[#D5C19D] bg-white px-2.5 py-1.5 text-[12px] text-[#2E2317]"
              >
                {targetOptions.length === 0 ? (
                  <option value="">（当前无可绑定目标，请先导入）</option>
                ) : (
                  targetOptions.map((o) => (
                    <option key={o.id} value={o.id}>
                      {o.label}
                    </option>
                  ))
                )}
              </select>
            </label>
            <label className="space-y-1">
              <div className="text-[11px] text-[#6B583F]">更新源类型</div>
              <select
                value={sourceKind}
                onChange={(e) =>
                  setSourceKind(e.target.value as TheaterUpdateSourceKind)
                }
                className="w-full rounded border border-[#D5C19D] bg-white px-2.5 py-1.5 text-[12px] text-[#2E2317]"
              >
                <option value="manifest_json">Manifest JSON（推荐全家桶）</option>
                <option value="github_release">GitHub Release（owner/repo）</option>
                <option value="direct_url">单文件直链 URL（ETag / SHA256）</option>
                <option value="local_path">本地文件或同步目录（离线热更新）</option>
              </select>
            </label>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <label className="space-y-1">
              <div className="text-[11px] text-[#6B583F]">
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
                className="w-full rounded border border-[#D5C19D] bg-white px-2.5 py-1.5 font-mono text-[11.5px] text-[#2E2317]"
              />
            </label>
            <label className="space-y-1">
              <div className="text-[11px] text-[#6B583F]">订阅备注名（可选，留空沿用资产名）</div>
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="例如：蛊真人全家桶更新源"
                className="w-full rounded border border-[#D5C19D] bg-white px-2.5 py-1.5 text-[12px] text-[#2E2317]"
              />
            </label>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
            <label className="space-y-1">
              <div className="text-[11px] text-[#6B583F]">加速镜像前缀（可选）</div>
              <input
                type="text"
                value={mirrorPrefix}
                onChange={(e) => setMirrorPrefix(e.target.value)}
                placeholder="例如：https://ghfast.top/"
                className="w-full rounded border border-[#D5C19D] bg-white px-2.5 py-1.5 font-mono text-[11.5px] text-[#2E2317]"
              />
            </label>
            <label className="space-y-1">
              <div className="text-[11px] text-[#6B583F]">文件名关键字过滤（可选）</div>
              <input
                type="text"
                value={assetPattern}
                onChange={(e) => setAssetPattern(e.target.value)}
                placeholder="多文件 Release/目录时过滤"
                className="w-full rounded border border-[#D5C19D] bg-white px-2.5 py-1.5 text-[12px] text-[#2E2317]"
              />
            </label>
            <label className="space-y-1">
              <div className="text-[11px] text-[#6B583F]">预设更新合并策略</div>
              <select
                value={presetMergePolicy}
                onChange={(e) =>
                  setPresetMergePolicy(e.target.value as TheaterPresetMergePolicy)
                }
                className="w-full rounded border border-[#D5C19D] bg-white px-2.5 py-1.5 text-[12px] text-[#2E2317]"
              >
                <option value="preserve_user_toggles">保留我的开关与采样参数（推荐）</option>
                <option value="replace_all">按新版全量重置开关与采样</option>
              </select>
            </label>
          </div>

          <div className="flex justify-end gap-2">
            <GrimoireButton
              variant="subtle"
              size="xs"
              onClick={() => setCreating(false)}
            >
              取消
            </GrimoireButton>
            <GrimoireButton
              variant="seal"
              size="xs"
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
          <div className="text-[13px] font-medium text-[#3E2E1E]">
            尚未绑定任何自动更新订阅
          </div>
          <p className="max-w-[440px] text-[11.5px] leading-relaxed">
            点击右上角「+ 新建更新订阅」，可把常用角色卡、世界书或预设绑定到作者的 Manifest JSON、GitHub Release、直链或本地网盘同步目录；更新时始终保留原 ID、历史存档与个人设置，并自动生成可一键回滚的快照。
          </p>
        </div>
      ) : (
        <div className="space-y-2.5">
          {subscriptions.map((sub) => {
            const check = checkResults[sub.id];
            const isBusy = busyId === sub.id;
            const backups = backupsBySubId[sub.id] ?? [];
            const showBackups = openBackupSubId === sub.id;
            return (
              <div
                key={sub.id}
                className="rounded-[8px] border border-[#DFCEAE] bg-[#FAF4E8] p-3.5 space-y-2.5 text-[12px]"
              >
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div className="min-w-0 flex-1 space-y-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="font-medium text-[#2C2117]">{sub.name}</span>
                      <span className="rounded bg-[#EFE3CC] px-1.5 py-0.5 text-[10.5px] text-[#5F4B34]">
                        {ASSET_KIND_LABELS[sub.assetKind]}
                      </span>
                      <span className="rounded border border-[#D9C6A4] px-1.5 py-0.5 text-[10.5px] text-[#6E5A42]">
                        {SOURCE_KIND_LABELS[sub.sourceKind]}
                      </span>
                      {sub.hasUpdate ? (
                        <span className="rounded bg-[#8E3535] px-1.5 py-0.5 text-[10.5px] font-medium text-[#FCF6EA]">
                          有新版本 {sub.latestVersion ?? ""}
                        </span>
                      ) : (
                        <span className="text-[10.5px] text-[#7D6B54]">
                          当前 {sub.installedVersion || "未记录版本"}
                        </span>
                      )}
                    </div>
                    <div className="truncate font-mono text-[11px] text-[#7D6950]">
                      {sub.source}
                      {sub.mirrorPrefix ? `（镜像：${sub.mirrorPrefix}）` : ""}
                    </div>
                    {sub.lastError && (
                      <div className="text-[11px] text-[#9A3535]">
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
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => void handleDelete(sub)}
                      className="cursor-pointer px-1.5 py-1 text-[11px] text-[#8E5B52] hover:text-[#8E3535]"
                    >
                      删除
                    </button>
                  </div>
                </div>

                {/* Live Diff preview after check */}
                {check && (check.summaryLines.length > 0 || check.changelog) && (
                  <div className="rounded border border-[#E4D4B5] bg-[#FDF9F0] px-3 py-2 space-y-1 text-[11.5px]">
                    {check.summaryLines.map((line, i) => (
                      <div key={i} className="text-[#453524]">
                        • {line}
                      </div>
                    ))}
                    {check.changelog && (
                      <div className="mt-1 whitespace-pre-wrap border-t border-[#ECE0C8] pt-1.5 text-[11px] text-[#6B5942]">
                        {check.changelog}
                      </div>
                    )}
                  </div>
                )}

                {/* Rollback backup history */}
                {showBackups && (
                  <div className="rounded border border-[#DECBA8] bg-[#FBF6EB] px-3 py-2 space-y-1.5 text-[11.5px]">
                    <div className="font-medium text-[#54412D]">
                      自动快照备份（最多保留 10 份）
                    </div>
                    {backups.length === 0 ? (
                      <div className="text-[11px] text-[#867259]">
                        暂无历史备份（首次应用更新时会自动创建）。
                      </div>
                    ) : (
                      backups.map((bak) => (
                        <div
                          key={bak.backupId}
                          className="flex flex-wrap items-center justify-between gap-2 border-t border-[#ECE0C8] pt-1.5"
                        >
                          <div className="text-[#3E2F20]">
                            <span>{bak.label}</span>
                            {bak.version && (
                              <span className="ml-1.5 font-mono text-[10.5px] text-[#7D6A50]">
                                ({bak.version})
                              </span>
                            )}
                            <span className="ml-2 font-mono text-[10.5px] text-[#8C785E]">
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
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
};
