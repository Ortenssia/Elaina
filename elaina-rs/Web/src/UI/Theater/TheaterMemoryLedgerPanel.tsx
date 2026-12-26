import React, { useEffect, useRef, useState } from "react";
import type {
  TheaterMemoryTable,
  TheaterMemoryTableUpdateMode,
} from "../../Service/theaterApi";
import { GrimoireButton } from "../Grimoire/GrimoireControls";
import { theaterFoley } from "./theaterFoley";

/**
 * Parses SillyTavern `st-memory-enhancement` table template JSON (`sheets`,
 * `table_database_templates`, `templates`, keyed sheet objects with `content: [[null, ...cols], ...]`,
 * or plain `{ name, columns, rows? }[]`) into Elaina `TheaterMemoryTable` sheets.
 */
export function parseStMemoryTemplateJson(rawJson: string): TheaterMemoryTable[] {
  const parsed = JSON.parse(rawJson) as unknown;
  const rawItems: Array<{ keyHint?: string; item: Record<string, unknown> }> = [];

  const pushCandidateList = (val: unknown) => {
    if (Array.isArray(val)) {
      for (const el of val) {
        if (el && typeof el === "object" && !Array.isArray(el)) {
          rawItems.push({ item: el as Record<string, unknown> });
        }
      }
    } else if (val && typeof val === "object") {
      for (const [k, v] of Object.entries(val as Record<string, unknown>)) {
        if (v && typeof v === "object" && !Array.isArray(v)) {
          rawItems.push({ keyHint: k, item: v as Record<string, unknown> });
        }
      }
    }
  };

  if (Array.isArray(parsed)) {
    pushCandidateList(parsed);
  } else if (parsed && typeof parsed === "object") {
    const root = parsed as Record<string, unknown>;
    if (root.sheets !== undefined) {
      pushCandidateList(root.sheets);
    } else if (root.table_database_templates !== undefined) {
      pushCandidateList(root.table_database_templates);
    } else if (root.templates !== undefined) {
      pushCandidateList(root.templates);
    } else if (root.tables !== undefined) {
      pushCandidateList(root.tables);
    } else if (
      typeof root.name === "string" ||
      typeof root.tableName === "string" ||
      Array.isArray(root.columns) ||
      Array.isArray(root.content)
    ) {
      rawItems.push({ item: root });
    } else {
      pushCandidateList(root);
    }
  }

  const tables: TheaterMemoryTable[] = [];
  const usedIds = new Set<string>();

  for (let idx = 0; idx < rawItems.length; idx += 1) {
    const { keyHint, item } = rawItems[idx];
    if (item.enable === false || item.enabled === false) continue;

    const name = String(
      item.name ?? item.tableName ?? item.title ?? keyHint ?? "",
    ).trim();
    if (!name) continue;

    let columns: string[] = [];
    let rows: string[][] = [];

    if (Array.isArray(item.columns) || Array.isArray(item.headers)) {
      const srcCols = (Array.isArray(item.columns) ? item.columns : item.headers) as unknown[];
      columns = srcCols.map((c) => String(c ?? "").trim()).filter(Boolean);
      if (Array.isArray(item.rows)) {
        rows = (item.rows as unknown[])
          .filter((r): r is unknown[] => Array.isArray(r))
          .map((r) => columns.map((_, cIdx) => String(r[cIdx] ?? "").trim()))
          .filter((r) => r.some((cell) => cell.length > 0));
      }
    } else if (Array.isArray(item.content) && Array.isArray(item.content[0])) {
      const headerRow = item.content[0] as unknown[];
      const keptColIndices: number[] = [];
      for (let c = 0; c < headerRow.length; c += 1) {
        const label = headerRow[c] == null ? "" : String(headerRow[c]).trim();
        if (!label) continue;
        keptColIndices.push(c);
        columns.push(label);
      }
      for (let r = 1; r < item.content.length; r += 1) {
        const rawRow = item.content[r];
        if (!Array.isArray(rawRow)) continue;
        const rowVals = keptColIndices.map((cIdx) =>
          rawRow[cIdx] == null ? "" : String(rawRow[cIdx]).trim(),
        );
        if (rowVals.some((cell) => cell.length > 0)) {
          rows.push(rowVals);
        }
      }
    }

    if (columns.length === 0) continue;

    const noteParts = [
      typeof item.note === "string" ? item.note.trim() : "",
      typeof item.description === "string" ? item.description.trim() : "",
      typeof item.initNode === "string" ? item.initNode.trim() : "",
      typeof item.updateNode === "string" ? item.updateNode.trim() : "",
    ].filter(Boolean);

    const rawUid = String(item.uid ?? item.id ?? "").trim();
    const safeSlug = (rawUid || name)
      .replace(/[^A-Za-z0-9_\u4e00-\u9fff-]+/g, "_")
      .slice(0, 28);
    let id = `tbl_st_${safeSlug || idx}`;
    if (usedIds.has(id)) id = `${id}_${idx}`;
    usedIds.add(id);

    tables.push({
      id,
      name,
      columns,
      rows,
      note: noteParts.join(" · "),
    });
  }

  if (tables.length === 0) {
    throw new Error("未在 JSON 中识别出有效的酒馆表格结构（需包含 sheets / table_database_templates / columns）");
  }
  return tables;
}

export interface TheaterMemoryLedgerPanelProps {
  tables: TheaterMemoryTable[];
  enabled: boolean;
  autoExtract: boolean;
  updateMode?: TheaterMemoryTableUpdateMode;
  busy: boolean;
  refreshing: boolean;
  onUpdate: (opts: {
    tables?: TheaterMemoryTable[];
    enabled?: boolean;
    autoExtract?: boolean;
    updateMode?: TheaterMemoryTableUpdateMode;
    initDefault?: boolean;
    upgradeTemplate?: boolean;
  }) => Promise<void>;
  onRefreshWithAi: () => Promise<void>;
}

export const TheaterMemoryLedgerPanel: React.FC<TheaterMemoryLedgerPanelProps> = ({
  tables,
  enabled,
  autoExtract,
  updateMode,
  busy,
  refreshing,
  onUpdate,
  onRefreshWithAi,
}) => {
  const effectiveMode: TheaterMemoryTableUpdateMode =
    updateMode ?? (autoExtract ? "sidecar" : "manual");
  const [draftTables, setDraftTables] = useState<TheaterMemoryTable[]>(tables);
  const draftTablesRef = useRef<TheaterMemoryTable[]>(tables);
  const cellDirtyRef = useRef(false);
  const onUpdateRef = useRef(onUpdate);
  onUpdateRef.current = onUpdate;
  const [activeSheetId, setActiveSheetId] = useState<string>(tables[0]?.id ?? "");
  const [addingSheet, setAddingSheet] = useState(false);
  const [newSheetName, setNewSheetName] = useState("");
  const [newSheetCols, setNewSheetCols] = useState("名称, 详情, 备注");
  const [importFeedback, setImportFeedback] = useState<string | null>(null);
  const stTemplateInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    setDraftTables(tables);
    draftTablesRef.current = tables;
    cellDirtyRef.current = false;
    setActiveSheetId((prev) =>
      tables.some((t) => t.id === prev) ? prev : (tables[0]?.id ?? ""),
    );
  }, [tables]);

  useEffect(() => {
    return () => {
      if (cellDirtyRef.current) {
        cellDirtyRef.current = false;
        void onUpdateRef.current({ tables: draftTablesRef.current });
      }
    };
  }, []);

  const activeSheet = draftTables.find((t) => t.id === activeSheetId) ?? draftTables[0] ?? null;

  const commitTables = (next: TheaterMemoryTable[]) => {
    cellDirtyRef.current = false;
    draftTablesRef.current = next;
    setDraftTables(next);
    void onUpdate({ tables: next });
  };

  const handleCellChange = (rowIdx: number, colIdx: number, value: string) => {
    if (!activeSheet) return;
    cellDirtyRef.current = true;
    setDraftTables((prev) => {
      const next = prev.map((sheet) => {
        if (sheet.id !== activeSheet.id) return sheet;
        const nextRows = sheet.rows.map((row, r) => {
          if (r !== rowIdx) return row;
          const copy = [...row];
          while (copy.length < sheet.columns.length) copy.push("");
          copy[colIdx] = value;
          return copy;
        });
        return { ...sheet, rows: nextRows };
      });
      draftTablesRef.current = next;
      return next;
    });
  };

  const handleCellBlur = () => {
    if (!cellDirtyRef.current) return;
    cellDirtyRef.current = false;
    void onUpdate({ tables: draftTablesRef.current });
  };

  const handleAddRow = () => {
    if (!activeSheet) return;
    theaterFoley.playClick("soft");
    const emptyRow = activeSheet.columns.map(() => "");
    const next = draftTables.map((sheet) =>
      sheet.id === activeSheet.id ? { ...sheet, rows: [...sheet.rows, emptyRow] } : sheet,
    );
    commitTables(next);
  };

  const handleDeleteRow = (rowIdx: number) => {
    if (!activeSheet) return;
    theaterFoley.playClick("soft");
    const next = draftTables.map((sheet) =>
      sheet.id === activeSheet.id
        ? { ...sheet, rows: sheet.rows.filter((_, idx) => idx !== rowIdx) }
        : sheet,
    );
    commitTables(next);
  };

  const handleCreateSheet = () => {
    const name = newSheetName.trim();
    const cols = newSheetCols
      .split(/[,，/|]+/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (!name || cols.length === 0) return;
    theaterFoley.playClick("brass");
    const id = `tbl_custom_${Date.now().toString(36)}`;
    const nextSheet: TheaterMemoryTable = {
      id,
      name,
      columns: cols,
      rows: [],
      note: "",
    };
    const next = [...draftTables, nextSheet];
    setActiveSheetId(id);
    setAddingSheet(false);
    setNewSheetName("");
    commitTables(next);
  };

  const handleDeleteSheet = (sheetId: string) => {
    theaterFoley.playClick("soft");
    const next = draftTables.filter((s) => s.id !== sheetId);
    if (activeSheetId === sheetId) {
      setActiveSheetId(next[0]?.id ?? "");
    }
    commitTables(next);
  };

  const handleImportStTemplateFile = async (files: FileList | null) => {
    const file = files?.[0];
    if (!file) return;
    try {
      const rawText = await file.text();
      if (!rawText.trim()) {
        setImportFeedback("所选 JSON 文件为空");
        return;
      }
      const imported = parseStMemoryTemplateJson(rawText);
      const merged = [...draftTables];
      let updatedCount = 0;
      let addedCount = 0;
      for (const sheet of imported) {
        const existingIdx = merged.findIndex(
          (t) => t.name.trim().toLowerCase() === sheet.name.trim().toLowerCase(),
        );
        if (existingIdx >= 0) {
          const prev = merged[existingIdx];
          const alignedRows =
            sheet.rows.length > 0
              ? sheet.rows
              : prev.rows.map((r) => sheet.columns.map((_, cIdx) => r[cIdx] ?? ""));
          merged[existingIdx] = {
            ...prev,
            name: sheet.name,
            columns: sheet.columns,
            rows: alignedRows,
            note: sheet.note || prev.note,
          };
          updatedCount += 1;
        } else {
          merged.push(sheet);
          addedCount += 1;
        }
      }
      cellDirtyRef.current = false;
      draftTablesRef.current = merged;
      setDraftTables(merged);
      setActiveSheetId(imported[0]?.id ?? merged[0]?.id ?? "");
      await onUpdate({ tables: merged, enabled: true });
      setImportFeedback(
        `已导入酒馆表格模板（新增 ${addedCount} 册${updatedCount > 0 ? `，更新 ${updatedCount} 册` : ""}）`,
      );
    } catch (err) {
      setImportFeedback(`导入失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      if (stTemplateInputRef.current) stTemplateInputRef.current.value = "";
    }
  };

  const totalRows = draftTables.reduce((acc, t) => acc + t.rows.length, 0);

  const needsSixSheetUpgrade =
    draftTables.length > 0 &&
    (!draftTables.some((t) => t.id === "tbl_map") ||
      !draftTables.some((t) => t.id === "tbl_quests") ||
      draftTables.some((t) => t.id === "tbl_characters" && t.columns.length < 5) ||
      draftTables.some((t) => t.id === "tbl_items" && t.columns.length < 5));

  return (
    <div className="flex-1 min-h-0 flex flex-col overflow-hidden text-[13px]">
      {/* Ledger Master Controls */}
      <div className="shrink-0 border-b border-[#DECBA8] bg-[#F7EEDD]/60 px-4 py-3.5 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-3 text-[13px]">
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                theaterFoley.playClick("soft");
                void onUpdate({ enabled: !enabled });
              }}
              className={`cursor-pointer font-medium transition-colors ${
                enabled ? "text-[#7A2A34]" : "text-[#7D6A50] hover:text-[#2F2418]"
              }`}
            >
              {enabled ? "● 已启用记忆表册" : "○ 未启用记忆表册"}
            </button>
            <span className="text-[#D4BE96]">|</span>
            <div
              className="inline-flex items-center rounded-md border border-[#D8C5A0] bg-[#FBF6EB] p-0.5 text-[12px]"
              title="后台旁路：由摘要模型在回复后异步更新，不向主提示词注入任何填表指令（推荐）；正文内联：由主模型在回复末尾输出隐藏更新标签；仅手动：仅通过手动编辑或 AI 梳理更新"
            >
              {(
                [
                  ["sidecar", "后台旁路"],
                  ["inline", "正文内联"],
                  ["manual", "仅手动"],
                ] as const
              ).map(([mode, label]) => (
                <button
                  key={mode}
                  type="button"
                  disabled={busy || !enabled}
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    void onUpdate({
                      updateMode: mode,
                      autoExtract: mode !== "manual",
                    });
                  }}
                  className={`cursor-pointer rounded px-2.5 py-1 transition-colors disabled:opacity-45 ${
                    effectiveMode === mode && enabled
                      ? "bg-[#38487E] text-[#FBF6EA] font-medium"
                      : "text-[#6E5B43] hover:text-[#2F2418]"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>
          <span className="font-mono text-[12px] tabular-nums text-[#836E55]">
            {draftTables.length} 册 · {totalRows} 行
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <GrimoireButton
            variant="seal"
            size="sm"
            disabled={busy || refreshing}
            onClick={() => {
              theaterFoley.playClick("brass");
              void onRefreshWithAi();
            }}
            title="调用摘要模型或主模型，通读近期剧情正文并自动增量填充/修订各分表"
          >
            {refreshing ? "正在梳理剧情…" : "✦ AI 梳理填表"}
          </GrimoireButton>
          {needsSixSheetUpgrade && (
            <GrimoireButton
              variant="parchment"
              size="sm"
              disabled={busy || refreshing}
              onClick={() => {
                theaterFoley.playClick("brass");
                void onUpdate({ upgradeTemplate: true, enabled: true });
              }}
              title="无损升级至新版六表结构（补齐地图与区域、任务与约定及人物衣装/物品细节列，保留所有已有记录）"
            >
              ✦ 升级至六表（保留数据）
            </GrimoireButton>
          )}
          <GrimoireButton
            variant="parchment"
            size="xs"
            disabled={busy || refreshing}
            onClick={() => {
              theaterFoley.playClick("soft");
              void onUpdate({ initDefault: true, enabled: true });
            }}
            className="!text-[12px]"
            title="重置为默认六册模板（时空与场景 / 地图与区域 / 人物与实时状态 / 背包与物品 / 任务与约定 / 重要事件与伏笔）"
          >
            重置六表模板
          </GrimoireButton>
          <GrimoireButton
            variant="parchment"
            size="xs"
            disabled={busy}
            onClick={() => {
              theaterFoley.playClick("soft");
              setAddingSheet((v) => !v);
            }}
            className="!text-[12px]"
          >
            {addingSheet ? "取消建表" : "+ 新增分表"}
          </GrimoireButton>
          <input
            ref={stTemplateInputRef}
            type="file"
            accept=".json,application/json"
            className="hidden"
            onChange={(e) => void handleImportStTemplateFile(e.target.files)}
          />
          <GrimoireButton
            variant="parchment"
            size="xs"
            disabled={busy}
            onClick={() => {
              theaterFoley.playClick("soft");
              stTemplateInputRef.current?.click();
            }}
            className="!text-[12px]"
            title="导入 SillyTavern st-memory-enhancement（记忆表格）JSON 模板并合并表头结构"
          >
            导入酒馆表格 JSON
          </GrimoireButton>
        </div>
        {importFeedback && (
          <div className="flex items-center justify-between gap-2 rounded-md border border-[#D4BD95]/80 bg-[#FBF6EB] px-3 py-1.5 text-[12.5px] text-[#5C4426]">
            <span className="truncate">{importFeedback}</span>
            <button
              type="button"
              onClick={() => setImportFeedback(null)}
              className="shrink-0 px-1 text-[13px] text-[#8E7757] hover:text-[#2F2418] cursor-pointer"
              aria-label="关闭提示"
            >
              ×
            </button>
          </div>
        )}

        {addingSheet && (
          <div className="rounded-lg border border-[#D4BD95] bg-[#FBF6EB] p-3 space-y-2.5">
            <div className="grid grid-cols-2 gap-2">
              <input
                type="text"
                value={newSheetName}
                onChange={(e) => setNewSheetName(e.target.value)}
                placeholder="分表名称（如：势力声望）"
                className="rounded-md border border-[#D8C29B] bg-white/80 px-2.5 py-1.5 text-[12.5px] text-[#2F2418] focus:border-[#7A2A34] focus:outline-none"
              />
              <input
                type="text"
                value={newSheetCols}
                onChange={(e) => setNewSheetCols(e.target.value)}
                placeholder="列名（逗号分隔）"
                className="rounded-md border border-[#D8C29B] bg-white/80 px-2.5 py-1.5 text-[12.5px] text-[#2F2418] focus:border-[#7A2A34] focus:outline-none"
              />
            </div>
            <div className="flex justify-end">
              <GrimoireButton variant="seal" size="sm" onClick={handleCreateSheet}>
                创建分表
              </GrimoireButton>
            </div>
          </div>
        )}
      </div>

      {/* Sheet Selector Tabs */}
      {draftTables.length === 0 ? (
        <div className="flex-1 flex flex-col items-center justify-center p-8 text-center text-[#7A6850] space-y-3.5">
          <div className="text-[14px] font-semibold text-[#463628]">
            当前篇章尚未启用通用记忆表册
          </div>
          <p className="max-w-[360px] text-[13px] leading-relaxed">
            适合所有角色卡的精细世界账簿：以六册结构（时空场景、地图与区域、人物衣装与状态、背包与物品、任务约定、事件伏笔）由后台副模型低成本同步，且在 @D1 注入不破坏云端缓存。
          </p>
          <GrimoireButton
            variant="seal"
            size="sm"
            disabled={busy}
            onClick={() => {
              theaterFoley.playClick("brass");
              void onUpdate({ initDefault: true, enabled: true, updateMode: "sidecar", autoExtract: true });
            }}
          >
            ✦ 立即启用六表世界账簿
          </GrimoireButton>
        </div>
      ) : (
        <>
          <div className="flex shrink-0 items-center gap-1.5 overflow-x-auto border-b border-[#E2D1B2] bg-[#FBF6EB]/90 px-3.5 py-2">
            {draftTables.map((sheet) => {
              const isActive = activeSheet?.id === sheet.id;
              return (
                <button
                  key={sheet.id}
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setActiveSheetId(sheet.id);
                  }}
                  className={`shrink-0 rounded-md px-3 py-1.5 text-[12.5px] transition-colors cursor-pointer ${
                    isActive
                      ? "bg-[#7A2A34] text-[#FBF5E8] font-medium"
                      : "text-[#634E36] hover:bg-[#EFE3CA]"
                  }`}
                >
                  {sheet.name} ({sheet.rows.length})
                </button>
              );
            })}
          </div>

          {/* Active Sheet Editable Parchment Table */}
          {activeSheet && (
            <div className="flex-1 min-h-0 overflow-y-auto p-4 space-y-3">
              <div className="flex items-center justify-between gap-2 text-[12.5px] text-[#7D6A50]">
                <span className="truncate">{activeSheet.note || "点击任意单元格可直接改写，失焦自动保存。"}</span>
                <div className="flex shrink-0 items-center gap-2">
                  <button
                    type="button"
                    onClick={handleAddRow}
                    className="rounded-full border border-[#38487E]/35 bg-[#38487E]/[0.06] px-2.5 py-0.5 text-[12px] font-medium text-[#38487E] transition-colors hover:bg-[#38487E]/14 cursor-pointer"
                  >
                    + 添加一行
                  </button>
                  {draftTables.length > 1 && (
                    <button
                      type="button"
                      onClick={() => handleDeleteSheet(activeSheet.id)}
                      className="rounded-full border border-[#9E3B49]/35 bg-[#9E3B49]/[0.05] px-2.5 py-0.5 text-[12px] font-medium text-[#963434] transition-colors hover:bg-[#9E3B49]/14 cursor-pointer"
                      title="删除当前分表"
                    >
                      删表
                    </button>
                  )}
                </div>
              </div>

              <div className="overflow-x-auto rounded-lg border border-[#D8C29B] bg-[#FCF8EE]">
                <table className="w-full border-collapse text-left text-[12.5px]">
                  <thead>
                    <tr className="border-b border-[#D8C29B] bg-[#F3E8D3]/80 text-[#5C4426]">
                      <th className="w-8 px-2 py-2 text-center font-mono text-[12px] opacity-75">
                        #
                      </th>
                      {activeSheet.columns.map((col, cIdx) => (
                        <th key={cIdx} className="px-2.5 py-2 font-semibold whitespace-nowrap">
                          {col}
                        </th>
                      ))}
                      <th className="w-9 px-1 py-2" />
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-[#E7D8BC]">
                    {activeSheet.rows.length === 0 ? (
                      <tr>
                        <td
                          colSpan={activeSheet.columns.length + 2}
                          className="px-4 py-6 text-center text-[12.5px] text-[#8E7B60]"
                        >
                          暂无记录；点击上方「✦ AI 梳理填表」自动填充，或点「+ 添加一行」手写录入。
                        </td>
                      </tr>
                    ) : (
                      activeSheet.rows.map((row, rIdx) => (
                        <tr key={rIdx} className="hover:bg-[#F7EEDD]/55 align-top">
                          <td className="px-2 py-2 text-center font-mono text-[12px] text-[#8E7B60]">
                            {rIdx}
                          </td>
                          {activeSheet.columns.map((_, cIdx) => (
                            <td key={cIdx} className="px-1.5 py-1.5 min-w-[96px]">
                              <input
                                type="text"
                                value={row[cIdx] ?? ""}
                                onChange={(e) => handleCellChange(rIdx, cIdx, e.target.value)}
                                onBlur={handleCellBlur}
                                placeholder="—"
                                className="w-full rounded bg-transparent px-1.5 py-1 text-[12.5px] text-[#2F231D] focus:bg-white/90 focus:outline-none focus:ring-1 focus:ring-[#C5A265]"
                              />
                            </td>
                          ))}
                          <td className="px-1 py-1.5 text-center">
                            <button
                              type="button"
                              onClick={() => handleDeleteRow(rIdx)}
                              title="删除此行"
                              aria-label={`删除第 ${rIdx + 1} 行`}
                              className="inline-flex h-7 w-7 items-center justify-center rounded-md text-[13px] text-[#9A8468] transition-colors hover:bg-[#9E3B49]/10 hover:text-[#8E313D] cursor-pointer"
                            >
                              ×
                            </button>
                          </td>
                        </tr>
                      ))
                    )}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </>
      )}
    </div>
  );
};

function shortSheetLabel(sheet: TheaterMemoryTable): string {
  switch (sheet.id) {
    case "tbl_scene":
      return "时空";
    case "tbl_map":
      return "地图";
    case "tbl_characters":
      return "人物";
    case "tbl_items":
      return "背包";
    case "tbl_quests":
      return "约定";
    case "tbl_events":
      return "事件";
    default:
      return sheet.name.slice(0, 4);
  }
}

export interface TheaterMemoryDockViewProps {
  tables: TheaterMemoryTable[];
  enabled: boolean;
  updateMode?: TheaterMemoryTableUpdateMode;
  busy: boolean;
  refreshing: boolean;
  onUpdate: (opts: {
    tables?: TheaterMemoryTable[];
    enabled?: boolean;
    autoExtract?: boolean;
    updateMode?: TheaterMemoryTableUpdateMode;
    initDefault?: boolean;
    upgradeTemplate?: boolean;
  }) => Promise<void>;
  onRefreshWithAi: () => Promise<void>;
  onOpenFullEditor: () => void;
}

/**
 * Compact, detail-card-driven World & Status Ledger rendered directly inside the
 * Right Dockable Status Wing (`.theater-folio-dock`) so players can inspect live
 * Scene / Map Exits / Character Outfits & States / Inventory / Quests alongside prose.
 */
export const TheaterMemoryDockView: React.FC<TheaterMemoryDockViewProps> = ({
  tables,
  enabled,
  updateMode,
  busy,
  refreshing,
  onUpdate,
  onRefreshWithAi,
  onOpenFullEditor,
}) => {
  const [activeSheetId, setActiveSheetId] = useState<string>(tables[0]?.id ?? "");
  const [editingRowKey, setEditingRowKey] = useState<string | null>(null);
  const [editRowDraft, setEditRowDraft] = useState<string[]>([]);

  useEffect(() => {
    setActiveSheetId((prev) =>
      tables.some((t) => t.id === prev) ? prev : (tables[0]?.id ?? ""),
    );
  }, [tables]);

  const activeSheet = tables.find((t) => t.id === activeSheetId) ?? tables[0] ?? null;
  const needsSixSheetUpgrade =
    tables.length > 0 &&
    (!tables.some((t) => t.id === "tbl_map") ||
      !tables.some((t) => t.id === "tbl_quests") ||
      tables.some((t) => t.id === "tbl_characters" && t.columns.length < 5) ||
      tables.some((t) => t.id === "tbl_items" && t.columns.length < 5));

  if (!enabled || tables.length === 0) {
    return (
      <div className="rounded-lg border border-dashed border-[#C5A265]/45 p-4 text-center space-y-3 text-[13px]">
        <div className="text-[13.5px] font-semibold">六表世界与细节账簿</div>
        <p className="opacity-85 leading-relaxed text-[12.5px]">
          实时记录当前时空场景、地图区域与连通路径、人物衣装与状态、背包物品存放处、任务约定及伏笔，后台副模型同步且不破坏缓存。
        </p>
        <button
          type="button"
          disabled={busy}
          onClick={() => {
            theaterFoley.playClick("brass");
            void onUpdate({
              initDefault: tables.length === 0,
              enabled: true,
              updateMode: "sidecar",
              autoExtract: true,
            });
          }}
          className="rounded-full border border-[#9E3B49]/55 bg-[#9E3B49] px-3.5 py-1.5 text-[12.5px] font-medium text-[#FDF8EE] hover:bg-[#862D3A] disabled:opacity-50 cursor-pointer"
        >
          ✦ 启用并后台自动记账
        </button>
      </div>
    );
  }

  const startEditRow = (rowIdx: number, row: string[]) => {
    if (!activeSheet) return;
    const padded = [...row];
    while (padded.length < activeSheet.columns.length) padded.push("");
    setEditingRowKey(`${activeSheet.id}:${rowIdx}`);
    setEditRowDraft(padded);
  };

  const saveEditRow = (rowIdx: number) => {
    if (!activeSheet) return;
    const next = tables.map((s) =>
      s.id === activeSheet.id
        ? { ...s, rows: s.rows.map((r, i) => (i === rowIdx ? editRowDraft : r)) }
        : s,
    );
    setEditingRowKey(null);
    void onUpdate({ tables: next });
  };

  const addQuickRow = () => {
    if (!activeSheet) return;
    theaterFoley.playClick("soft");
    const emptyRow = activeSheet.columns.map(() => "");
    const newIdx = activeSheet.rows.length;
    const next = tables.map((s) =>
      s.id === activeSheet.id ? { ...s, rows: [...s.rows, emptyRow] } : s,
    );
    void onUpdate({ tables: next });
    setEditingRowKey(`${activeSheet.id}:${newIdx}`);
    setEditRowDraft(emptyRow);
  };

  const deleteRow = (rowIdx: number) => {
    if (!activeSheet) return;
    theaterFoley.playClick("soft");
    const next = tables.map((s) =>
      s.id === activeSheet.id
        ? { ...s, rows: s.rows.filter((_, i) => i !== rowIdx) }
        : s,
    );
    if (editingRowKey === `${activeSheet.id}:${rowIdx}`) setEditingRowKey(null);
    void onUpdate({ tables: next });
  };

  const modeBadge =
    updateMode === "inline" ? "内联" : updateMode === "manual" ? "手动" : "旁路同步";

  return (
    <div className="flex flex-col gap-2.5 text-[12.5px]">
      {/* Compact Dock Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-1.5">
        <span className="rounded-full border border-[#C5A265]/45 px-2.5 py-0.5 text-[12px] opacity-85">
          {modeBadge}
        </span>
        <div className="flex flex-wrap items-center gap-1.5">
          {needsSixSheetUpgrade && (
            <button
              type="button"
              disabled={busy || refreshing}
              onClick={() => {
                theaterFoley.playClick("brass");
                void onUpdate({ upgradeTemplate: true, enabled: true });
              }}
              className="rounded-md border border-[#9E3B49]/45 px-2 py-1 text-[12px] font-medium text-[#9E3B49] transition-colors hover:bg-[#9E3B49]/10 cursor-pointer"
              title="无损补齐地图/任务及人物衣装、背包细节列"
            >
              升六表
            </button>
          )}
          <button
            type="button"
            disabled={busy || refreshing}
            onClick={() => {
              theaterFoley.playClick("brass");
              void onRefreshWithAi();
            }}
            className="rounded-md border border-[#C5A265]/50 px-2 py-1 text-[12px] transition-colors hover:border-[#A88652] disabled:opacity-45 cursor-pointer"
            title="立即调用副模型通读近文并增量更新细节"
          >
            {refreshing ? "梳理中…" : "✦ AI梳理"}
          </button>
          <button
            type="button"
            disabled={busy || !activeSheet}
            onClick={addQuickRow}
            className="rounded-md border border-[#C5A265]/45 px-2 py-1 text-[12px] transition-colors hover:border-[#A88652] cursor-pointer"
            title="在当前分表新增一条记录"
          >
            + 记一条
          </button>
          <button
            type="button"
            onClick={() => {
              theaterFoley.playDrawerRustle();
              onOpenFullEditor();
            }}
            className="rounded-md border border-[#C5A265]/40 px-2 py-1 text-[12px] opacity-85 transition-opacity hover:opacity-100 cursor-pointer"
            title="在备忘抽屉中以完整表格模式编辑与建表"
          >
            全表
          </button>
        </div>
      </div>

      {/* Sheet Switcher Pills */}
      <div className="flex flex-wrap gap-1.5">
        {tables.map((sheet) => {
          const active = activeSheet?.id === sheet.id;
          return (
            <button
              key={sheet.id}
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                setEditingRowKey(null);
                setActiveSheetId(sheet.id);
              }}
              className={`rounded-md border px-2.5 py-1 text-[12px] transition-colors cursor-pointer ${
                active
                  ? "border-[#9E3B49]/65 bg-[#9E3B49] font-medium text-[#FDF8EE]"
                  : "border-[#C5A265]/35 opacity-85 hover:border-[#B08A4E] hover:opacity-100"
              }`}
              title={sheet.name}
            >
              <span>{shortSheetLabel(sheet)}</span>
              {sheet.rows.length > 0 && (
                <span className="ml-1 font-mono text-[12px] tabular-nums opacity-85">
                  {sheet.rows.length}
                </span>
              )}
            </button>
          );
        })}
      </div>

      {/* Active Sheet Detail Cards */}
      {activeSheet && (
        <div className="space-y-2.5">
          {activeSheet.rows.length === 0 ? (
            <div className="rounded-lg border border-dashed border-[#C5A265]/40 px-3 py-4 text-center text-[12.5px] leading-relaxed opacity-80">
              「{activeSheet.name}」尚无条目，推进剧情后将自动入账，也可点上方「✦ AI梳理」或「+ 记一条」。
            </div>
          ) : (
            activeSheet.rows.map((row, rIdx) => {
              const rowKey = `${activeSheet.id}:${rIdx}`;
              const isEditing = editingRowKey === rowKey;
              if (isEditing) {
                return (
                  <div
                    key={rowKey}
                    className="rounded-lg border border-[#B08A4E]/65 bg-black/[0.03] p-2.5 space-y-2"
                  >
                    {activeSheet.columns.map((col, cIdx) => (
                      <label key={cIdx} className="block space-y-1">
                        <span className="text-[12px] opacity-80">{col}</span>
                        <input
                          type="text"
                          value={editRowDraft[cIdx] ?? ""}
                          onChange={(e) => {
                            const val = e.target.value;
                            setEditRowDraft((prev) => {
                              const copy = [...prev];
                              copy[cIdx] = val;
                              return copy;
                            });
                          }}
                          className="w-full rounded-md border border-[#C5A265]/50 bg-transparent px-2 py-1 text-[12.5px] focus:border-[#9E3B49] focus:outline-none"
                        />
                      </label>
                    ))}
                    <div className="flex justify-end gap-2 pt-1">
                      <button
                        type="button"
                        onClick={() => setEditingRowKey(null)}
                        className="rounded-md border border-[#C5A265]/45 px-2.5 py-1 text-[12px] cursor-pointer"
                      >
                        取消
                      </button>
                      <button
                        type="button"
                        onClick={() => saveEditRow(rIdx)}
                        className="rounded-md bg-[#9E3B49] px-2.5 py-1 text-[12px] font-medium text-[#FDF8EE] cursor-pointer"
                      >
                        保存
                      </button>
                    </div>
                  </div>
                );
              }

              const title = (row[0] ?? "").trim() || `记录 #${rIdx + 1}`;
              const isMapSheet = activeSheet.id === "tbl_map";

              return (
                <div
                  key={rowKey}
                  className="group rounded-lg border border-[#C5A265]/35 bg-black/[0.02] p-2.5 space-y-1.5 transition-colors hover:border-[#B08A4E]/65 focus-within:border-[#B08A4E]/65"
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="font-semibold text-[13px] leading-snug break-words">
                      {activeSheet.id === "tbl_scene" && row[1]?.trim()
                        ? `${row[1].trim()} · ${title}`
                        : title}
                    </div>
                    <div className="flex shrink-0 items-center gap-1 opacity-75 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100 focus-within:opacity-100">
                      <button
                        type="button"
                        onClick={() => startEditRow(rIdx, row)}
                        className="rounded-md border border-[#C5A265]/45 px-2 py-0.5 text-[12px] font-medium transition-colors hover:border-[#A88652] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[#9E3B49] cursor-pointer"
                      >
                        编辑
                      </button>
                      <button
                        type="button"
                        onClick={() => deleteRow(rIdx)}
                        className="inline-flex h-6 w-6 items-center justify-center rounded-md text-[13px] opacity-75 transition-colors hover:opacity-100 hover:bg-[#9E3B49]/10 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[#9E3B49] cursor-pointer"
                        title="删除此条"
                        aria-label={`删除 ${title}`}
                      >
                        ×
                      </button>
                    </div>
                  </div>

                  {/* Detail Fields */}
                  <div className="space-y-1 text-[12.5px] leading-relaxed">
                    {activeSheet.columns.map((col, cIdx) => {
                      if (cIdx === 0) return null;
                      if (activeSheet.id === "tbl_scene" && cIdx === 1 && row[1]?.trim()) return null;
                      const val = (row[cIdx] ?? "").trim();
                      if (!val) return null;

                      // Render connected map exits as visual path chips
                      if (isMapSheet && cIdx === 2) {
                        const exits = val
                          .split(/[；;、,，\n]+/)
                          .map((s) => s.trim())
                          .filter(Boolean);
                        return (
                          <div key={cIdx} className="space-y-1">
                            <div className="text-[12px] opacity-75">{col}</div>
                            <div className="flex flex-wrap gap-1.5">
                              {exits.map((ex, exIdx) => (
                                <span
                                  key={exIdx}
                                  className="rounded-md border border-[#C5A265]/45 px-2 py-0.5 text-[12px]"
                                >
                                  → {ex}
                                </span>
                              ))}
                            </div>
                          </div>
                        );
                      }

                      return (
                        <div key={cIdx} className="flex gap-1.5">
                          <span className="shrink-0 opacity-70">{col}：</span>
                          <span className="break-words opacity-95">{val}</span>
                        </div>
                      );
                    })}
                  </div>
                </div>
              );
            })
          )}
        </div>
      )}
    </div>
  );
};
