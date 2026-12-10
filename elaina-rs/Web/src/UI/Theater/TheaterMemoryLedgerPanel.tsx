import React, { useEffect, useState } from "react";
import type {
  TheaterMemoryTable,
  TheaterMemoryTableUpdateMode,
} from "../../Service/theaterApi";
import { GrimoireButton } from "../Grimoire/GrimoireControls";
import { theaterFoley } from "./theaterFoley";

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
  const [activeSheetId, setActiveSheetId] = useState<string>(tables[0]?.id ?? "");
  const [addingSheet, setAddingSheet] = useState(false);
  const [newSheetName, setNewSheetName] = useState("");
  const [newSheetCols, setNewSheetCols] = useState("名称, 详情, 备注");

  useEffect(() => {
    setDraftTables(tables);
    setActiveSheetId((prev) =>
      tables.some((t) => t.id === prev) ? prev : (tables[0]?.id ?? ""),
    );
  }, [tables]);

  const activeSheet = draftTables.find((t) => t.id === activeSheetId) ?? draftTables[0] ?? null;

  const commitTables = (next: TheaterMemoryTable[]) => {
    setDraftTables(next);
    void onUpdate({ tables: next });
  };

  const handleCellChange = (rowIdx: number, colIdx: number, value: string) => {
    if (!activeSheet) return;
    setDraftTables((prev) =>
      prev.map((sheet) => {
        if (sheet.id !== activeSheet.id) return sheet;
        const nextRows = sheet.rows.map((row, r) => {
          if (r !== rowIdx) return row;
          const copy = [...row];
          while (copy.length < sheet.columns.length) copy.push("");
          copy[colIdx] = value;
          return copy;
        });
        return { ...sheet, rows: nextRows };
      }),
    );
  };

  const handleCellBlur = () => {
    void onUpdate({ tables: draftTables });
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

  const totalRows = draftTables.reduce((acc, t) => acc + t.rows.length, 0);

  return (
    <div className="flex-1 min-h-0 flex flex-col overflow-hidden text-[12px]">
      {/* Ledger Master Controls */}
      <div className="shrink-0 border-b border-[#DECBA8] bg-[#F7EEDD]/60 px-4 py-3 space-y-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-3 text-[11.5px]">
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
              className="inline-flex items-center rounded border border-[#D8C5A0] bg-[#FBF6EB] p-0.5 text-[10.5px]"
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
                  className={`cursor-pointer rounded px-1.5 py-0.5 transition-colors disabled:opacity-45 ${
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
          <span className="font-mono text-[10.5px] text-[#836E55]">
            {draftTables.length} 册 · {totalRows} 行
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <GrimoireButton
            variant="seal"
            size="xs"
            disabled={busy || refreshing}
            onClick={() => {
              theaterFoley.playClick("brass");
              void onRefreshWithAi();
            }}
            title="调用摘要模型或主模型，通读近期剧情正文并自动增量填充/修订各分表"
          >
            {refreshing ? "正在梳理剧情…" : "✦ AI 梳理填表"}
          </GrimoireButton>
          <GrimoireButton
            variant="parchment"
            size="xs"
            disabled={busy || refreshing}
            onClick={() => {
              theaterFoley.playClick("soft");
              void onUpdate({ initDefault: true, enabled: true });
            }}
            title="恢复默认四册模板（时空与场景 / 人物与关系 / 重要事件 / 物品与约定）"
          >
            初始化四表模板
          </GrimoireButton>
          <GrimoireButton
            variant="parchment"
            size="xs"
            disabled={busy}
            onClick={() => {
              theaterFoley.playClick("soft");
              setAddingSheet((v) => !v);
            }}
          >
            {addingSheet ? "取消建表" : "+ 新增分表"}
          </GrimoireButton>
        </div>

        {addingSheet && (
          <div className="rounded-lg border border-[#D4BD95] bg-[#FBF6EB] p-2.5 space-y-2">
            <div className="grid grid-cols-2 gap-2">
              <input
                type="text"
                value={newSheetName}
                onChange={(e) => setNewSheetName(e.target.value)}
                placeholder="分表名称（如：势力声望）"
                className="rounded border border-[#D8C29B] bg-white/80 px-2 py-1 text-[11.5px] text-[#2F2418] focus:border-[#7A2A34] focus:outline-none"
              />
              <input
                type="text"
                value={newSheetCols}
                onChange={(e) => setNewSheetCols(e.target.value)}
                placeholder="列名（逗号分隔）"
                className="rounded border border-[#D8C29B] bg-white/80 px-2 py-1 text-[11.5px] text-[#2F2418] focus:border-[#7A2A34] focus:outline-none"
              />
            </div>
            <div className="flex justify-end">
              <GrimoireButton variant="seal" size="xs" onClick={handleCreateSheet}>
                创建分表
              </GrimoireButton>
            </div>
          </div>
        )}
      </div>

      {/* Sheet Selector Tabs */}
      {draftTables.length === 0 ? (
        <div className="flex-1 flex flex-col items-center justify-center p-8 text-center text-[#7A6850] space-y-3">
          <div className="text-[13px] font-medium text-[#463628]">
            当前篇章尚未启用通用记忆表册
          </div>
          <p className="max-w-[320px] text-[11.5px] leading-relaxed">
            适合不带 MVU 变量的普通角色卡：以结构化四册（时空场景、人物关系、重要事件、物品约定）稳固长篇剧情事实，避免失忆与设定漂移。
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
            ✦ 立即启用四表记忆账簿
          </GrimoireButton>
        </div>
      ) : (
        <>
          <div className="flex shrink-0 items-center gap-1 overflow-x-auto border-b border-[#E2D1B2] bg-[#FBF6EB]/90 px-3 py-1.5">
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
                  className={`shrink-0 rounded-md px-2.5 py-1 text-[11px] transition-colors cursor-pointer ${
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
            <div className="flex-1 min-h-0 overflow-y-auto p-3.5 space-y-2.5">
              <div className="flex items-center justify-between gap-2 text-[11px] text-[#7D6A50]">
                <span className="truncate">{activeSheet.note || "点击任意单元格可直接改写，失焦自动保存。"}</span>
                <div className="flex shrink-0 items-center gap-2">
                  <button
                    type="button"
                    onClick={handleAddRow}
                    className="font-medium text-[#38487E] hover:underline cursor-pointer"
                  >
                    + 添加一行
                  </button>
                  {draftTables.length > 1 && (
                    <button
                      type="button"
                      onClick={() => handleDeleteSheet(activeSheet.id)}
                      className="text-[#963434]/80 hover:text-[#963434] hover:underline cursor-pointer"
                      title="删除当前分表"
                    >
                      删表
                    </button>
                  )}
                </div>
              </div>

              <div className="overflow-x-auto rounded-lg border border-[#D8C29B] bg-[#FCF8EE]">
                <table className="w-full border-collapse text-left text-[11.5px]">
                  <thead>
                    <tr className="border-b border-[#D8C29B] bg-[#F3E8D3]/80 text-[#5C4426]">
                      <th className="w-7 px-2 py-1.5 text-center font-mono text-[10px] opacity-75">
                        #
                      </th>
                      {activeSheet.columns.map((col, cIdx) => (
                        <th key={cIdx} className="px-2 py-1.5 font-semibold whitespace-nowrap">
                          {col}
                        </th>
                      ))}
                      <th className="w-7 px-1 py-1.5" />
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-[#E7D8BC]">
                    {activeSheet.rows.length === 0 ? (
                      <tr>
                        <td
                          colSpan={activeSheet.columns.length + 2}
                          className="px-3 py-5 text-center text-[11px] text-[#8E7B60]"
                        >
                          暂无记录；点击上方「✦ AI 梳理填表」自动填充，或点「+ 添加一行」手写录入。
                        </td>
                      </tr>
                    ) : (
                      activeSheet.rows.map((row, rIdx) => (
                        <tr key={rIdx} className="hover:bg-[#F7EEDD]/55 align-top">
                          <td className="px-2 py-1.5 text-center font-mono text-[10px] text-[#8E7B60]">
                            {rIdx}
                          </td>
                          {activeSheet.columns.map((_, cIdx) => (
                            <td key={cIdx} className="px-1.5 py-1 min-w-[92px]">
                              <input
                                type="text"
                                value={row[cIdx] ?? ""}
                                onChange={(e) => handleCellChange(rIdx, cIdx, e.target.value)}
                                onBlur={handleCellBlur}
                                placeholder="—"
                                className="w-full rounded bg-transparent px-1 py-0.5 text-[11.5px] text-[#2F231D] focus:bg-white/90 focus:outline-none focus:ring-1 focus:ring-[#C5A265]"
                              />
                            </td>
                          ))}
                          <td className="px-1 py-1 text-center">
                            <button
                              type="button"
                              onClick={() => handleDeleteRow(rIdx)}
                              title="删除此行"
                              className="text-[11px] text-[#9A8468] hover:text-[#8E313D] cursor-pointer px-1"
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
