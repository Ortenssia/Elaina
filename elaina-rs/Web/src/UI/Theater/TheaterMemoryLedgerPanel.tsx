import React, { useEffect, useRef, useState } from "react";
import type {
  TheaterMemoryTable,
  TheaterMemoryTableUpdateMode,
} from "../../Service/theaterApi";
import { GrimoireButton } from "../Grimoire/GrimoireControls";
import { theaterFoley } from "./theaterFoley";
import type {
  LedgerFieldDisplayItem,
  LedgerFieldPillTone,
} from "./TheaterLedgerFieldParser";

export type { LedgerFieldDisplayItem, LedgerFieldPillTone };

const LEDGER_OK_TAGS = new Set([
  "已承认",
  "已完成",
  "已兑现",
  "已确认",
  "已获得",
  "已达成",
  "已解决",
  "已解锁",
]);

const LEDGER_INFO_TAGS = new Set([
  "已知",
  "情报",
  "线索",
  "穿着",
  "衣着",
  "外貌",
  "发型",
  "配饰",
  "身体",
  "情绪",
  "位置",
  "所在",
  "状态",
  "态度",
  "目标",
  "关系",
  "氛围",
  "天气",
  "时间",
]);

const LEDGER_WARN_TAGS = new Set([
  "未兑现",
  "待办",
  "约定",
  "期限",
  "怀疑",
  "动摇",
  "警戒",
  "注意",
  "待确认",
  "未完成",
]);

const LEDGER_ROSE_TAGS = new Set([
  "未揭穿",
  "未明",
  "秘密",
  "风险",
  "隐瞒",
  "隐患",
  "弱点",
  "危机",
  "伤势",
  "禁忌",
]);

const INLINE_KNOWN_PREFIX_SPLIT_RE =
  /\s+(?=(?:已知|未兑现|未揭穿|未明|已承认|待办|秘密|风险|穿着|衣着|外貌|发型|身体|情绪|位置|状态|态度|目标)[:：])/;

function splitClausesRespectingBrackets(line: string): string[] {
  const result: string[] = [];
  let buf = "";
  let depth = 0;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (ch === "(" || ch === "（" || ch === "【" || ch === "[") {
      depth += 1;
      buf += ch;
      continue;
    }
    if (ch === ")" || ch === "）" || ch === "】" || ch === "]") {
      if (depth > 0) depth -= 1;
      buf += ch;
      continue;
    }
    if ((ch === "；" || ch === ";") && depth === 0) {
      const trimmed = buf.trim();
      if (trimmed) result.push(trimmed);
      buf = "";
      continue;
    }
    buf += ch;
  }
  const tail = buf.trim();
  if (tail) result.push(tail);
  return result;
}

function classifyLedgerPrefixTone(tag: string): LedgerFieldPillTone {
  if (LEDGER_OK_TAGS.has(tag)) return "ok";
  if (LEDGER_WARN_TAGS.has(tag)) return "warn";
  if (LEDGER_ROSE_TAGS.has(tag)) return "rose";
  if (LEDGER_INFO_TAGS.has(tag)) return "info";
  return "neutral";
}

/**
 * Pure display formatter that splits dense semicolon/newline-joined memory ledger cell values
 * into structured clauses with optional semantic prefix tags (without mutating underlying data).
 * Kept self-contained here (mirrored in `TheaterLedgerFieldParser.ts`) so standalone transpiler
 * checks on `TheaterMemoryLedgerPanel.tsx` resolve with zero extra runtime imports.
 */
export function parseLedgerFieldDisplayItems(rawValue: string): LedgerFieldDisplayItem[] {
  const normalized = String(rawValue ?? "").trim();
  if (!normalized) return [];

  const rawLines = normalized
    .split(/\r?\n+/)
    .map((line) => line.trim().replace(/^[-•·*]\s*/, ""))
    .filter(Boolean);

  const clauses: string[] = [];
  for (const line of rawLines) {
    const semiParts = splitClausesRespectingBrackets(line);
    for (const part of semiParts) {
      const subParts = part
        .split(INLINE_KNOWN_PREFIX_SPLIT_RE)
        .map((s) => s.trim())
        .filter(Boolean);
      clauses.push(...subParts);
    }
  }

  return clauses.map((clause) => {
    const prefixMatch = /^([^\s：:，,。；;、()（）【】\[\]]{1,8})[:：]\s*(.+)$/.exec(clause);
    if (prefixMatch) {
      const candidateTag = prefixMatch[1].trim();
      const body = prefixMatch[2].trim();
      const isKnownTag =
        LEDGER_OK_TAGS.has(candidateTag) ||
        LEDGER_INFO_TAGS.has(candidateTag) ||
        LEDGER_WARN_TAGS.has(candidateTag) ||
        LEDGER_ROSE_TAGS.has(candidateTag);
      if (
        body &&
        !/^https?$/i.test(candidateTag) &&
        (isKnownTag || candidateTag.length <= 6)
      ) {
        return {
          tag: candidateTag,
          tone: classifyLedgerPrefixTone(candidateTag),
          text: body,
        };
      }
    }
    return { text: clause };
  });
}

function getLedgerPillClasses(tone: LedgerFieldPillTone | undefined): {
  pill: string;
  dot: string;
} {
  switch (tone) {
    case "ok":
      return {
        pill: "border border-[rgba(16,185,129,0.34)] bg-[rgba(16,185,129,0.11)] text-[var(--th-ink-primary)]",
        dot: "bg-[#10B981]",
      };
    case "info":
      return {
        pill: "border border-[rgba(59,130,246,0.34)] bg-[rgba(59,130,246,0.11)] text-[var(--th-ink-primary)]",
        dot: "bg-[#3B82F6]",
      };
    case "warn":
      return {
        pill: "border border-[rgba(217,119,6,0.38)] bg-[rgba(217,119,6,0.12)] text-[var(--th-ink-primary)]",
        dot: "bg-[#D97706]",
      };
    case "rose":
      return {
        pill: "border border-[rgba(225,29,72,0.34)] bg-[rgba(225,29,72,0.11)] text-[var(--th-ink-primary)]",
        dot: "bg-[#E11D48]",
      };
    default:
      return {
        pill: "border border-[var(--th-border)] bg-[var(--th-bg-subtle)] text-[var(--th-ink-secondary)]",
        dot: "bg-[var(--th-ink-muted)]",
      };
  }
}

function renderLedgerFieldIcon(columnName: string, sheetId: string): React.ReactNode {
  const col = columnName.trim();
  const baseProps = {
    width: 14,
    height: 14,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.85,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    className: "shrink-0 text-[var(--th-ink-muted)]",
    "aria-hidden": true as const,
  };

  if (/外貌|衣装|穿着|衣着|服饰|外观|发型|造型/.test(col)) {
    return (
      <svg {...baseProps}>
        <path d="M20.38 3.46 16 2a4 4 0 0 1-8 0L3.62 3.46a2 2 0 0 0-1.34 2.23l.58 3.47a1 1 0 0 0 .99.84H6v10c0 1.1.9 2 2 2h8a2 2 0 0 0 2-2V10h2.15a1 1 0 0 0 .99-.84l.58-3.47a2 2 0 0 0-1.34-2.23z" />
      </svg>
    );
  }
  if (/身心|情绪|健康|状态|体感|心理|好感|心境/.test(col)) {
    return (
      <svg {...baseProps}>
        <path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z" />
      </svg>
    );
  }
  if (/态度|关系|玩家|数值|信任|身份|人物|角色/.test(col)) {
    return (
      <svg {...baseProps}>
        <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
        <circle cx="9" cy="7" r="4" />
        <path d="M22 21v-2a4 4 0 0 0-3-3.87" />
        <path d="M16 3.13a4 4 0 0 1 0 7.75" />
      </svg>
    );
  }
  if (/情报|秘密|承诺|约定|未兑现|线索|隐瞒|风险|目标|任务/.test(col) || sheetId === "tbl_quests") {
    return (
      <svg {...baseProps}>
        <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z" />
        <path d="m9 12 2 2 4-4" />
      </svg>
    );
  }
  if (/地点|位置|地图|区域|路径|出口|连通|去向|场所/.test(col) || sheetId === "tbl_map") {
    return (
      <svg {...baseProps}>
        <path d="M20 10c0 6-8 12-8 12s-8-6-8-12a8 8 0 0 1 16 0Z" />
        <circle cx="12" cy="10" r="3" />
      </svg>
    );
  }
  if (/时间|时空|天气|氛围|日期|阶段/.test(col) || sheetId === "tbl_scene") {
    return (
      <svg {...baseProps}>
        <circle cx="12" cy="12" r="10" />
        <polyline points="12 6 12 12 16 14" />
      </svg>
    );
  }
  if (/物品|背包|道具|存放|数量|装备|持有/.test(col) || sheetId === "tbl_items") {
    return (
      <svg {...baseProps}>
        <path d="m7.5 4.27 9 5.15" />
        <path d="M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z" />
        <path d="m3.3 7 8.7 5 8.7-5" />
        <path d="M12 22V12" />
      </svg>
    );
  }
  if (/事件|伏笔|进展|结果|影响/.test(col) || sheetId === "tbl_events") {
    return (
      <svg {...baseProps}>
        <path d="m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z" />
      </svg>
    );
  }
  return (
    <svg {...baseProps}>
      <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
      <polyline points="14 2 14 8 20 8" />
      <line x1="16" y1="13" x2="8" y2="13" />
      <line x1="16" y1="17" x2="8" y2="17" />
    </svg>
  );
}

const LONG_FIELD_COLLAPSE_ITEMS = 4;
const LONG_FIELD_COLLAPSE_CHARS = 220;
const LONG_FIELD_PREVIEW_CHARS = 200;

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

const OVERLAPPING_NATIVE_STATUS_SHEET_IDS = new Set([
  "tbl_scene",
  "tbl_characters",
  "tbl_items",
  "tbl_quests",
]);

/**
 * Build the compact 2-sheet Spatial + Event Memory Ledger (`地图与区域` + `重要事件与伏笔`)
 * for cards that already provide a native status bar / MVU panel, preserving any existing
 * `tbl_map`, `tbl_events`, and user custom sheets while removing overlapping status sheets.
 */
export function buildCompactSpatialEventTables(
  existing: TheaterMemoryTable[],
): TheaterMemoryTable[] {
  const defaultMap: TheaterMemoryTable = {
    id: "tbl_map",
    name: "地图与区域",
    columns: ["区域/地点名", "所属/方位", "连通路径", "环境特征与设施", "探索状态与隐藏线索"],
    rows: [],
    note: "记录已出场或提及的空间地点、相邻通道/出入口、关键设施锁具与探索状态，防止空间拓扑漂移",
  };
  const defaultEvents: TheaterMemoryTable = {
    id: "tbl_events",
    name: "重要事件与伏笔",
    columns: ["时间/阶段", "地点", "关键经过与细节", "已知后果与未解伏笔"],
    rows: [],
    note: "按时间顺序留存高信息密度事件：保留具体人名、数字、关键证词、原话线索与未解伏笔",
  };

  const existingMap = existing.find((t) => t.id === "tbl_map");
  const existingEvents = existing.find((t) => t.id === "tbl_events");
  const customSheets = existing.filter(
    (t) =>
      t.id !== "tbl_map" &&
      t.id !== "tbl_events" &&
      !OVERLAPPING_NATIVE_STATUS_SHEET_IDS.has(t.id),
  );

  return [existingMap ?? defaultMap, existingEvents ?? defaultEvents, ...customSheets];
}

export interface TheaterMemoryLedgerPanelProps {
  tables: TheaterMemoryTable[];
  enabled: boolean;
  autoExtract: boolean;
  updateMode?: TheaterMemoryTableUpdateMode;
  hasCardStatusBar?: boolean;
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
  hasCardStatusBar = false,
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
  const [viewMode, setViewMode] = useState<"cards" | "table">("cards");
  const [editingRowKey, setEditingRowKey] = useState<string | null>(null);
  const [editRowDraft, setEditRowDraft] = useState<string[]>([]);
  const [expandedFields, setExpandedFields] = useState<Record<string, boolean>>({});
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
    const newIdx = activeSheet.rows.length;
    const next = draftTables.map((sheet) =>
      sheet.id === activeSheet.id ? { ...sheet, rows: [...sheet.rows, emptyRow] } : sheet,
    );
    commitTables(next);
    if (viewMode === "cards") {
      setEditingRowKey(`${activeSheet.id}:${newIdx}`);
      setEditRowDraft(emptyRow);
    }
  };

  const handleStartCardEditRow = (rowIdx: number, row: string[]) => {
    if (!activeSheet) return;
    const padded = [...row];
    while (padded.length < activeSheet.columns.length) padded.push("");
    setEditingRowKey(`${activeSheet.id}:${rowIdx}`);
    setEditRowDraft(padded);
  };

  const handleSaveCardEditRow = (rowIdx: number) => {
    if (!activeSheet) return;
    const next = draftTables.map((sheet) =>
      sheet.id === activeSheet.id
        ? { ...sheet, rows: sheet.rows.map((r, i) => (i === rowIdx ? editRowDraft : r)) }
        : sheet,
    );
    setEditingRowKey(null);
    commitTables(next);
  };

  const toggleLedgerFieldExpanded = (fieldKey: string) => {
    setExpandedFields((prev) => ({
      ...prev,
      [fieldKey]: !prev[fieldKey],
    }));
  };

  const handleDeleteRow = (rowIdx: number) => {
    if (!activeSheet) return;
    theaterFoley.playClick("soft");
    const next = draftTables.map((sheet) =>
      sheet.id === activeSheet.id
        ? { ...sheet, rows: sheet.rows.filter((_, idx) => idx !== rowIdx) }
        : sheet,
    );
    if (editingRowKey === `${activeSheet.id}:${rowIdx}`) {
      setEditingRowKey(null);
    }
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

  const hasOverlappingFullSheets = draftTables.some((t) =>
    OVERLAPPING_NATIVE_STATUS_SHEET_IDS.has(t.id),
  );
  const isCompactSpatialEventOnly =
    draftTables.length > 0 &&
    !hasOverlappingFullSheets &&
    draftTables.some((t) => t.id === "tbl_map") &&
    draftTables.some((t) => t.id === "tbl_events");

  const needsSixSheetUpgrade =
    draftTables.length > 0 &&
    !isCompactSpatialEventOnly &&
    (!draftTables.some((t) => t.id === "tbl_map") ||
      !draftTables.some((t) => t.id === "tbl_quests") ||
      draftTables.some((t) => t.id === "tbl_characters" && t.columns.length < 5) ||
      draftTables.some((t) => t.id === "tbl_items" && t.columns.length < 5));

  const handleSlimToCompactTwoSheets = () => {
    theaterFoley.playClick("brass");
    const compact = buildCompactSpatialEventTables(draftTables);
    setEditingRowKey(null);
    setActiveSheetId(compact[0]?.id ?? "tbl_map");
    cellDirtyRef.current = false;
    draftTablesRef.current = compact;
    setDraftTables(compact);
    void onUpdate({
      tables: compact,
      enabled: true,
      updateMode: effectiveMode,
      autoExtract: effectiveMode !== "manual",
    });
  };

  return (
    <div className="flex-1 min-h-0 flex flex-col overflow-hidden text-[13px] text-[var(--th-ink-primary)]">
      {/* Ledger Master Controls */}
      <div className="shrink-0 border-b border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-4 py-3.5 space-y-3">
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
                enabled
                  ? "text-[var(--th-accent)]"
                  : "text-[var(--th-ink-muted)] hover:text-[var(--th-ink-primary)]"
              }`}
            >
              {enabled ? "● 已启用记忆表册" : "○ 未启用记忆表册"}
            </button>
            <span className="text-[var(--th-border-strong)]">|</span>
            <div
              className="inline-flex items-center rounded-md border border-[var(--th-border)] bg-[var(--th-bg-elevated)] p-0.5 text-[12.5px]"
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
                      ? "bg-[var(--th-accent)] text-[var(--th-accent-ink)] font-medium"
                      : "text-[var(--th-ink-secondary)] hover:text-[var(--th-ink-primary)]"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>
          <span className="font-mono text-[12px] tabular-nums text-[var(--th-ink-muted)]">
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
          {!isCompactSpatialEventOnly && (
            <GrimoireButton
              variant="parchment"
              size="xs"
              disabled={busy || refreshing}
              onClick={handleSlimToCompactTwoSheets}
              className="!text-[12.5px]"
              title="保留「地图与区域」「重要事件与伏笔」已有记录，移除与原卡状态栏/四元意识重叠的时空、人物、背包、任务表"
            >
              精简两表（地图+事件）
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
            className="!text-[12.5px]"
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
            className="!text-[12.5px]"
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
            className="!text-[12.5px]"
            title="导入 SillyTavern st-memory-enhancement（记忆表格）JSON 模板并合并表头结构"
          >
            导入酒馆表格 JSON
          </GrimoireButton>
        </div>
        {hasCardStatusBar && enabled && hasOverlappingFullSheets && (
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[rgba(217,119,6,0.42)] bg-[rgba(217,119,6,0.11)] px-3 py-2 text-[12.5px] leading-[1.55] text-[var(--th-ink-primary)]">
            <span className="min-w-0 flex-1">
              当前卡已自带状态栏，「时空 / 人物 / 背包 / 任务」会与原卡状态栏重复记账并产生时序冲突；建议精简为「地图 + 事件」两表（保留已有记录）。
            </span>
            <button
              type="button"
              disabled={busy || refreshing}
              onClick={handleSlimToCompactTwoSheets}
              className="shrink-0 rounded-md border border-[var(--th-accent)] bg-[var(--th-accent)] px-2.5 py-1 text-[12px] font-medium text-[var(--th-accent-ink)] hover:opacity-90 disabled:opacity-50 cursor-pointer"
            >
              一键精简为两表
            </button>
          </div>
        )}

        {importFeedback && (
          <div className="flex items-center justify-between gap-2 rounded-md border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-3 py-1.5 text-[12.5px] text-[var(--th-ink-secondary)]">
            <span className="truncate">{importFeedback}</span>
            <button
              type="button"
              onClick={() => setImportFeedback(null)}
              className="shrink-0 px-1 text-[13px] text-[var(--th-ink-muted)] hover:text-[var(--th-ink-primary)] cursor-pointer"
              aria-label="关闭提示"
            >
              ×
            </button>
          </div>
        )}

        {addingSheet && (
          <div className="rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-elevated)] p-3 space-y-2.5">
            <div className="grid grid-cols-2 gap-2">
              <input
                type="text"
                value={newSheetName}
                onChange={(e) => setNewSheetName(e.target.value)}
                placeholder="分表名称（如：势力声望）"
                className="rounded-md border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-2.5 py-1.5 text-[13px] text-[var(--th-ink-primary)] focus:border-[var(--th-accent)] focus:outline-none"
              />
              <input
                type="text"
                value={newSheetCols}
                onChange={(e) => setNewSheetCols(e.target.value)}
                placeholder="列名（逗号分隔）"
                className="rounded-md border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-2.5 py-1.5 text-[13px] text-[var(--th-ink-primary)] focus:border-[var(--th-accent)] focus:outline-none"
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
        <div className="flex-1 flex flex-col items-center justify-center p-8 text-center text-[var(--th-ink-secondary)] space-y-3.5">
          <div className="text-[14px] font-semibold text-[var(--th-ink-primary)]">
            当前篇章尚未启用通用记忆表册
          </div>
          <p className="max-w-[380px] text-[13px] leading-[1.68] text-[var(--th-ink-muted)]">
            {hasCardStatusBar
              ? "检测到当前卡自带状态栏：推荐仅启用「地图与区域 + 重要事件与伏笔」精简两表，补足空间拓扑与伏笔记录，同时避免与原卡状态栏、四元意识和情节记忆重复冲突。"
              : "适合无状态栏纯文字卡的精细世界账簿：以六册结构（时空场景、地图与区域、人物衣装与状态、背包与物品、任务约定、事件伏笔）由后台副模型低成本同步。"}
          </p>
          <div className="flex flex-wrap items-center justify-center gap-2">
            {hasCardStatusBar ? (
              <>
                <GrimoireButton
                  variant="seal"
                  size="sm"
                  disabled={busy}
                  onClick={handleSlimToCompactTwoSheets}
                >
                  ✦ 启用精简两表（地图 + 事件）
                </GrimoireButton>
                <GrimoireButton
                  variant="parchment"
                  size="sm"
                  disabled={busy}
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    void onUpdate({
                      initDefault: true,
                      enabled: true,
                      updateMode: "sidecar",
                      autoExtract: true,
                    });
                  }}
                >
                  仍启用完整六表
                </GrimoireButton>
              </>
            ) : (
              <GrimoireButton
                variant="seal"
                size="sm"
                disabled={busy}
                onClick={() => {
                  theaterFoley.playClick("brass");
                  void onUpdate({
                    initDefault: true,
                    enabled: true,
                    updateMode: "sidecar",
                    autoExtract: true,
                  });
                }}
              >
                ✦ 立即启用六表世界账簿
              </GrimoireButton>
            )}
          </div>
        </div>
      ) : (
        <>
          <div className="flex shrink-0 flex-wrap items-center gap-1.5 border-b border-[var(--th-border)] bg-[var(--th-bg-surface)] px-3.5 py-2.5">
            {draftTables.map((sheet) => {
              const isActive = activeSheet?.id === sheet.id;
              return (
                <button
                  key={sheet.id}
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setEditingRowKey(null);
                    setActiveSheetId(sheet.id);
                  }}
                  className={`rounded-md px-2.5 py-1 text-[12.5px] transition-colors cursor-pointer ${
                    isActive
                      ? "bg-[var(--th-accent)] text-[var(--th-accent-ink)] font-medium"
                      : "border border-[var(--th-border)] bg-[var(--th-bg-elevated)] text-[var(--th-ink-secondary)] hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)]"
                  }`}
                >
                  {sheet.name} ({sheet.rows.length})
                </button>
              );
            })}
          </div>

          {/* Active Sheet Structured Reading Cards (default) or Multi-Line Table */}
          {activeSheet && (
            <div className="flex-1 min-h-0 overflow-y-auto p-4 space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2 text-[12.5px] text-[var(--th-ink-muted)]">
                <span className="min-w-0 flex-1 leading-relaxed">
                  {activeSheet.note || "以阅读卡片完整展示每条记录，点「编辑」可修改任意字段。"}
                </span>
                <div className="flex shrink-0 items-center gap-1.5">
                  <div
                    className="inline-flex items-center rounded-md border border-[var(--th-border)] bg-[var(--th-bg-elevated)] p-0.5 text-[12px]"
                    title="切换阅读卡片视图或宽表格视图"
                  >
                    {(
                      [
                        ["cards", "卡片"],
                        ["table", "表格"],
                      ] as const
                    ).map(([mode, label]) => (
                      <button
                        key={mode}
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setViewMode(mode);
                        }}
                        className={`cursor-pointer rounded px-2 py-0.5 transition-colors ${
                          viewMode === mode
                            ? "bg-[var(--th-accent)] text-[var(--th-accent-ink)] font-medium"
                            : "text-[var(--th-ink-secondary)] hover:text-[var(--th-ink-primary)]"
                        }`}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                  <button
                    type="button"
                    onClick={handleAddRow}
                    className="rounded-full border border-[var(--th-border-strong)] bg-[var(--th-bg-elevated)] px-2.5 py-0.5 text-[12px] font-medium text-[var(--th-ink-primary)] transition-colors hover:bg-[var(--th-bg-hover)] cursor-pointer"
                  >
                    + 添加一行
                  </button>
                  {draftTables.length > 1 && (
                    <button
                      type="button"
                      onClick={() => handleDeleteSheet(activeSheet.id)}
                      className="rounded-full border border-[var(--th-danger)] bg-[var(--th-danger-soft)] px-2.5 py-0.5 text-[12px] font-medium text-[var(--th-danger)] transition-opacity hover:opacity-85 cursor-pointer"
                      title="删除当前分表"
                    >
                      删表
                    </button>
                  )}
                </div>
              </div>

              {viewMode === "cards" ? (
                <div className="space-y-3">
                  {activeSheet.rows.length === 0 ? (
                    <div className="rounded-[var(--th-radius-card,12px)] border border-dashed border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-4 py-6 text-center text-[13px] leading-[1.65] text-[var(--th-ink-muted)]">
                      暂无记录；点击上方「✦ AI 梳理填表」自动填充，或点「+ 添加一行」手写录入。
                    </div>
                  ) : (
                    activeSheet.rows.map((row, rIdx) => {
                      const rowKey = `${activeSheet.id}:${rIdx}`;
                      const isEditing = editingRowKey === rowKey;
                      if (isEditing) {
                        return (
                          <div
                            key={rowKey}
                            className="rounded-[var(--th-radius-card,12px)] border border-[var(--th-border-strong)] bg-[var(--th-bg-elevated)] p-3.5 space-y-3"
                          >
                            <div className="text-[12.5px] font-semibold text-[var(--th-ink-secondary)]">
                              编辑记录 #{rIdx + 1}
                            </div>
                            {activeSheet.columns.map((col, cIdx) => {
                              const val = editRowDraft[cIdx] ?? "";
                              const useTextarea =
                                val.length > 36 || val.includes("\n") || val.includes("；");
                              return (
                                <label key={cIdx} className="block space-y-1.5">
                                  <span className="flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--th-ink-secondary)]">
                                    {renderLedgerFieldIcon(col, activeSheet.id)}
                                    <span>{col}</span>
                                  </span>
                                  {useTextarea ? (
                                    <textarea
                                      rows={3}
                                      value={val}
                                      onChange={(e) => {
                                        const nextVal = e.target.value;
                                        setEditRowDraft((prev) => {
                                          const copy = [...prev];
                                          copy[cIdx] = nextVal;
                                          return copy;
                                        });
                                      }}
                                      className="w-full rounded-[var(--th-radius-control,7px)] border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-2.5 py-2 text-[13px] leading-[1.6] text-[var(--th-ink-primary)] focus:border-[var(--th-accent)] focus:outline-none resize-y"
                                    />
                                  ) : (
                                    <input
                                      type="text"
                                      value={val}
                                      onChange={(e) => {
                                        const nextVal = e.target.value;
                                        setEditRowDraft((prev) => {
                                          const copy = [...prev];
                                          copy[cIdx] = nextVal;
                                          return copy;
                                        });
                                      }}
                                      className="w-full rounded-[var(--th-radius-control,7px)] border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-2.5 py-1.5 text-[13px] leading-[1.55] text-[var(--th-ink-primary)] focus:border-[var(--th-accent)] focus:outline-none"
                                    />
                                  )}
                                </label>
                              );
                            })}
                            <div className="flex justify-end gap-2 pt-1">
                              <button
                                type="button"
                                onClick={() => setEditingRowKey(null)}
                                className="rounded-[var(--th-radius-control,7px)] border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-3 py-1 text-[12.5px] text-[var(--th-ink-secondary)] hover:bg-[var(--th-bg-hover)] cursor-pointer"
                              >
                                取消
                              </button>
                              <button
                                type="button"
                                onClick={() => handleSaveCardEditRow(rIdx)}
                                className="rounded-[var(--th-radius-control,7px)] bg-[var(--th-accent)] px-3 py-1 text-[12.5px] font-medium text-[var(--th-accent-ink)] hover:opacity-90 cursor-pointer"
                              >
                                保存
                              </button>
                            </div>
                          </div>
                        );
                      }

                      const title = (row[0] ?? "").trim() || `记录 #${rIdx + 1}`;
                      const isMapSheet = activeSheet.id === "tbl_map";
                      const visibleFieldIndices: number[] = [];
                      for (let cIdx = 1; cIdx < activeSheet.columns.length; cIdx += 1) {
                        if (activeSheet.id === "tbl_scene" && cIdx === 1 && row[1]?.trim()) {
                          continue;
                        }
                        if ((row[cIdx] ?? "").trim()) visibleFieldIndices.push(cIdx);
                      }

                      return (
                        <article
                          key={rowKey}
                          className="rounded-[var(--th-radius-card,12px)] border border-[var(--th-border)] bg-[var(--th-bg-elevated)] p-3.5 space-y-3 transition-colors hover:border-[var(--th-border-strong)]"
                        >
                          <div className="flex items-start justify-between gap-2 pb-2 border-b border-[var(--th-border)]">
                            <div className="min-w-0 flex items-baseline gap-2">
                              <span className="shrink-0 font-mono text-[12px] text-[var(--th-ink-muted)]">
                                #{rIdx + 1}
                              </span>
                              <h4 className="font-semibold text-[14px] leading-snug text-[var(--th-ink-primary)] break-words">
                                {activeSheet.id === "tbl_scene" && row[1]?.trim()
                                  ? `${row[1].trim()} · ${title}`
                                  : title}
                              </h4>
                            </div>
                            <div className="flex shrink-0 items-center gap-1">
                              <button
                                type="button"
                                onClick={() => handleStartCardEditRow(rIdx, row)}
                                className="rounded-[var(--th-radius-control,7px)] border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-2.5 py-0.5 text-[12px] font-medium text-[var(--th-ink-secondary)] transition-colors hover:border-[var(--th-border-strong)] hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] cursor-pointer"
                              >
                                编辑
                              </button>
                              <button
                                type="button"
                                onClick={() => handleDeleteRow(rIdx)}
                                className="inline-flex h-6 w-6 items-center justify-center rounded-[var(--th-radius-control,7px)] text-[13px] text-[var(--th-ink-muted)] transition-colors hover:bg-[var(--th-danger-soft)] hover:text-[var(--th-danger)] cursor-pointer"
                                title="删除此条"
                                aria-label={`删除 ${title}`}
                              >
                                ×
                              </button>
                            </div>
                          </div>

                          {visibleFieldIndices.length > 0 && (
                            <div className="space-y-3">
                              {visibleFieldIndices.map((cIdx, fieldPos) => {
                                const col = activeSheet.columns[cIdx];
                                const val = (row[cIdx] ?? "").trim();
                                const fieldKey = `${rowKey}:${cIdx}`;
                                const isExpanded = Boolean(expandedFields[fieldKey]);

                                if (isMapSheet && cIdx === 2) {
                                  const exits = val
                                    .split(/[；;、,，\n]+/)
                                    .map((s) => s.trim())
                                    .filter(Boolean);
                                  return (
                                    <section
                                      key={cIdx}
                                      className={
                                        fieldPos > 0
                                          ? "border-t border-[var(--th-border)] pt-2.5 space-y-1.5"
                                          : "space-y-1.5"
                                      }
                                    >
                                      <div className="flex items-center gap-1.5 text-[12.5px] font-semibold text-[var(--th-ink-secondary)]">
                                        {renderLedgerFieldIcon(col, activeSheet.id)}
                                        <span>{col}</span>
                                      </div>
                                      <div className="flex flex-wrap gap-1.5">
                                        {exits.map((ex, exIdx) => (
                                          <span
                                            key={exIdx}
                                            className="rounded-md border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-2.5 py-0.5 text-[13px] leading-snug text-[var(--th-ink-primary)] break-words"
                                          >
                                            {ex.startsWith("→") ? ex : `→ ${ex}`}
                                          </span>
                                        ))}
                                      </div>
                                    </section>
                                  );
                                }

                                const items = parseLedgerFieldDisplayItems(val);
                                const isSingleUntaggedProse =
                                  items.length === 1 && !items[0].tag;
                                const isLongSingleProse =
                                  isSingleUntaggedProse &&
                                  items[0].text.length > LONG_FIELD_COLLAPSE_CHARS;
                                const isCollapsibleList =
                                  items.length > LONG_FIELD_COLLAPSE_ITEMS;
                                const visibleItems =
                                  isCollapsibleList && !isExpanded
                                    ? items.slice(0, LONG_FIELD_COLLAPSE_ITEMS)
                                    : items;
                                const hiddenCount = items.length - visibleItems.length;

                                return (
                                  <section
                                    key={cIdx}
                                    className={
                                      fieldPos > 0
                                        ? "border-t border-[var(--th-border)] pt-2.5 space-y-1.5"
                                        : "space-y-1.5"
                                    }
                                  >
                                    <div className="flex items-center justify-between gap-2">
                                      <div className="flex min-w-0 items-center gap-1.5 text-[12.5px] font-semibold text-[var(--th-ink-secondary)]">
                                        {renderLedgerFieldIcon(col, activeSheet.id)}
                                        <span className="truncate">{col}</span>
                                      </div>
                                      {items.length > 1 && (
                                        <span className="shrink-0 font-mono text-[12px] tabular-nums text-[var(--th-ink-muted)]">
                                          {items.length} 项
                                        </span>
                                      )}
                                    </div>

                                    {isSingleUntaggedProse ? (
                                      <div className="text-[13.5px] leading-[1.68] text-[var(--th-ink-primary)] break-words select-text">
                                        <p className="m-0">
                                          {isLongSingleProse && !isExpanded
                                            ? `${items[0].text.slice(0, LONG_FIELD_PREVIEW_CHARS).trimEnd()}…`
                                            : items[0].text}
                                        </p>
                                        {isLongSingleProse && (
                                          <button
                                            type="button"
                                            onClick={() => toggleLedgerFieldExpanded(fieldKey)}
                                            className="mt-1.5 inline-flex items-center gap-1 text-[12.5px] font-medium text-[var(--th-accent)] hover:underline cursor-pointer"
                                          >
                                            {isExpanded ? "收起 ▴" : "展开全文 ▾"}
                                          </button>
                                        )}
                                      </div>
                                    ) : (
                                      <div className="space-y-1.5 text-[13.5px] leading-[1.68] text-[var(--th-ink-primary)] select-text">
                                        {visibleItems.map((item, itemIdx) => {
                                          const pillTheme = item.tag
                                            ? getLedgerPillClasses(item.tone)
                                            : null;
                                          return (
                                            <div key={itemIdx} className="flex items-start gap-2">
                                              {item.tag && pillTheme ? (
                                                <span
                                                  className={`mt-[3px] inline-flex shrink-0 items-center gap-1.5 rounded px-1.5 py-0.5 text-[12px] font-medium leading-tight ${pillTheme.pill}`}
                                                >
                                                  <span
                                                    className={`h-1.5 w-1.5 rounded-full ${pillTheme.dot}`}
                                                    aria-hidden="true"
                                                  />
                                                  {item.tag}
                                                </span>
                                              ) : (
                                                <span
                                                  className="mt-[10px] h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--th-border-strong)]"
                                                  aria-hidden="true"
                                                />
                                              )}
                                              <span className="min-w-0 flex-1 break-words">
                                                {item.text}
                                              </span>
                                            </div>
                                          );
                                        })}
                                        {isCollapsibleList && (
                                          <button
                                            type="button"
                                            onClick={() => toggleLedgerFieldExpanded(fieldKey)}
                                            className="pt-0.5 inline-flex items-center gap-1 text-[12.5px] font-medium text-[var(--th-accent)] hover:underline cursor-pointer"
                                          >
                                            {isExpanded
                                              ? "收起 ▴"
                                              : `展开其余 ${hiddenCount} 项 ▾`}
                                          </button>
                                        )}
                                      </div>
                                    )}
                                  </section>
                                );
                              })}
                            </div>
                          )}
                        </article>
                      );
                    })
                  )}
                </div>
              ) : (
                <div className="overflow-x-auto rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-elevated)]">
                  <table className="w-full border-collapse text-left text-[13px]">
                    <thead>
                      <tr className="border-b border-[var(--th-border)] bg-[var(--th-bg-subtle)] text-[var(--th-ink-secondary)]">
                        <th className="w-8 px-2 py-2.5 text-center font-mono text-[12px] text-[var(--th-ink-muted)]">
                          #
                        </th>
                        {activeSheet.columns.map((col, cIdx) => (
                          <th
                            key={cIdx}
                            className="px-2.5 py-2.5 text-[12.5px] font-semibold whitespace-nowrap"
                          >
                            {col}
                          </th>
                        ))}
                        <th className="w-9 px-1 py-2.5" />
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-[var(--th-border)]">
                      {activeSheet.rows.length === 0 ? (
                        <tr>
                          <td
                            colSpan={activeSheet.columns.length + 2}
                            className="px-4 py-6 text-center text-[13px] text-[var(--th-ink-muted)]"
                          >
                            暂无记录；点击上方「✦ AI 梳理填表」自动填充，或点「+ 添加一行」手写录入。
                          </td>
                        </tr>
                      ) : (
                        activeSheet.rows.map((row, rIdx) => (
                          <tr key={rIdx} className="hover:bg-[var(--th-bg-hover)] align-top">
                            <td className="px-2 py-2 text-center font-mono text-[12px] text-[var(--th-ink-muted)]">
                              {rIdx + 1}
                            </td>
                            {activeSheet.columns.map((_, cIdx) => (
                              <td key={cIdx} className="px-1.5 py-1.5 min-w-[168px]">
                                <textarea
                                  rows={2}
                                  value={row[cIdx] ?? ""}
                                  onChange={(e) => handleCellChange(rIdx, cIdx, e.target.value)}
                                  onBlur={handleCellBlur}
                                  placeholder="—"
                                  className="w-full rounded bg-transparent px-1.5 py-1 text-[13px] leading-[1.55] text-[var(--th-ink-primary)] focus:bg-[var(--th-bg-surface)] focus:outline-none focus:ring-1 focus:ring-[var(--th-accent)] resize-y"
                                />
                              </td>
                            ))}
                            <td className="px-1 py-1.5 text-center">
                              <button
                                type="button"
                                onClick={() => handleDeleteRow(rIdx)}
                                title="删除此行"
                                aria-label={`删除第 ${rIdx + 1} 行`}
                                className="inline-flex h-7 w-7 items-center justify-center rounded-md text-[13px] text-[var(--th-ink-muted)] transition-colors hover:bg-[var(--th-danger-soft)] hover:text-[var(--th-danger)] cursor-pointer"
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
              )}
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
  hasCardStatusBar?: boolean;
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
  hasCardStatusBar = false,
  busy,
  refreshing,
  onUpdate,
  onRefreshWithAi,
  onOpenFullEditor,
}) => {
  const [activeSheetId, setActiveSheetId] = useState<string>(tables[0]?.id ?? "");
  const [editingRowKey, setEditingRowKey] = useState<string | null>(null);
  const [editRowDraft, setEditRowDraft] = useState<string[]>([]);
  const [expandedFields, setExpandedFields] = useState<Record<string, boolean>>({});

  useEffect(() => {
    setActiveSheetId((prev) =>
      tables.some((t) => t.id === prev) ? prev : (tables[0]?.id ?? ""),
    );
  }, [tables]);

  const toggleFieldExpanded = (fieldKey: string) => {
    setExpandedFields((prev) => ({
      ...prev,
      [fieldKey]: !prev[fieldKey],
    }));
  };

  const activeSheet = tables.find((t) => t.id === activeSheetId) ?? tables[0] ?? null;
  const dockHasOverlapping = tables.some((t) => OVERLAPPING_NATIVE_STATUS_SHEET_IDS.has(t.id));
  const dockIsCompact =
    tables.length > 0 &&
    !dockHasOverlapping &&
    tables.some((t) => t.id === "tbl_map") &&
    tables.some((t) => t.id === "tbl_events");
  const needsSixSheetUpgrade =
    tables.length > 0 &&
    !dockIsCompact &&
    (!tables.some((t) => t.id === "tbl_map") ||
      !tables.some((t) => t.id === "tbl_quests") ||
      tables.some((t) => t.id === "tbl_characters" && t.columns.length < 5) ||
      tables.some((t) => t.id === "tbl_items" && t.columns.length < 5));

  if (!enabled || tables.length === 0) {
    return (
      <div className="rounded-[var(--th-radius-card,12px)] border border-dashed border-[var(--th-border-strong)] bg-[var(--th-bg-elevated)] p-4 text-center space-y-3 text-[13px]">
        <div className="text-[13.5px] font-semibold text-[var(--th-ink-primary)]">
          {hasCardStatusBar ? "精简空间与事件账簿" : "六表世界与细节账簿"}
        </div>
        <p className="text-[12.5px] leading-[1.65] text-[var(--th-ink-secondary)]">
          {hasCardStatusBar
            ? "当前卡已自带状态栏，推荐仅启用「地图与区域 + 重要事件」两表，防与原卡状态栏重复冲突。"
            : "实时记录当前时空场景、地图区域与连通路径、人物衣装与状态、背包物品存放处、任务约定及伏笔，后台副模型同步且不破坏缓存。"}
        </p>
        <button
          type="button"
          disabled={busy}
          onClick={() => {
            theaterFoley.playClick("brass");
            if (hasCardStatusBar && tables.length === 0) {
              void onUpdate({
                tables: buildCompactSpatialEventTables([]),
                enabled: true,
                updateMode: "sidecar",
                autoExtract: true,
              });
            } else {
              void onUpdate({
                initDefault: tables.length === 0,
                enabled: true,
                updateMode: "sidecar",
                autoExtract: true,
              });
            }
          }}
          className="rounded-full border border-[var(--th-accent)] bg-[var(--th-accent)] px-3.5 py-1.5 text-[12.5px] font-medium text-[var(--th-accent-ink)] transition-opacity hover:opacity-90 disabled:opacity-50 cursor-pointer"
        >
          {hasCardStatusBar ? "✦ 启用精简两表（地图 + 事件）" : "✦ 启用并后台自动记账"}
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
    updateMode === "inline" ? "内联同步" : updateMode === "manual" ? "仅手动" : "旁路同步";

  return (
    <div className="flex flex-col gap-3 text-[13px] text-[var(--th-ink-primary)]">
      {/* Compact Dock Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="inline-flex items-center gap-1.5 rounded-full border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-2.5 py-0.5 text-[12px] font-medium text-[var(--th-ink-secondary)]">
          <span className="h-1.5 w-1.5 rounded-full bg-[var(--th-accent)]" aria-hidden="true" />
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
              className="rounded-[var(--th-radius-control,7px)] border border-[var(--th-accent)] bg-[var(--th-accent-soft)] px-2.5 py-1 text-[12px] font-medium text-[var(--th-accent)] transition-opacity hover:opacity-85 cursor-pointer"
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
            className="inline-flex items-center gap-1 rounded-[var(--th-radius-control,7px)] border border-[var(--th-border-strong)] bg-[var(--th-bg-elevated)] px-2.5 py-1 text-[12.5px] font-medium text-[var(--th-ink-primary)] transition-colors hover:bg-[var(--th-bg-hover)] disabled:opacity-45 cursor-pointer"
            title="立即调用副模型通读近文并增量更新细节"
          >
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d="m12 3-1.912 5.813a2 2 0 0 1-1.275 1.275L3 12l5.813 1.912a2 2 0 0 1 1.275 1.275L12 21l1.912-5.813a2 2 0 0 1 1.275-1.275L21 12l-5.813-1.912a2 2 0 0 1-1.275-1.275L12 3Z" />
            </svg>
            <span>{refreshing ? "梳理中…" : "AI梳理"}</span>
          </button>
          <button
            type="button"
            disabled={busy || !activeSheet}
            onClick={addQuickRow}
            className="rounded-[var(--th-radius-control,7px)] border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2.5 py-1 text-[12.5px] text-[var(--th-ink-secondary)] transition-colors hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] disabled:opacity-45 cursor-pointer"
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
            className="rounded-[var(--th-radius-control,7px)] border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2.5 py-1 text-[12.5px] text-[var(--th-ink-secondary)] transition-colors hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] cursor-pointer"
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
              className={`inline-flex items-center gap-1 rounded-[var(--th-radius-control,7px)] border px-2.5 py-1 text-[12.5px] transition-colors cursor-pointer ${
                active
                  ? "border-[var(--th-accent)] bg-[var(--th-accent)] font-medium text-[var(--th-accent-ink)]"
                  : "border-[var(--th-border)] bg-[var(--th-bg-elevated)] text-[var(--th-ink-secondary)] hover:border-[var(--th-border-strong)] hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)]"
              }`}
              title={sheet.name}
            >
              <span>{shortSheetLabel(sheet)}</span>
              {sheet.rows.length > 0 && (
                <span
                  className={`font-mono text-[12px] tabular-nums ${
                    active ? "opacity-90" : "text-[var(--th-ink-muted)]"
                  }`}
                >
                  {sheet.rows.length}
                </span>
              )}
            </button>
          );
        })}
      </div>

      {/* Active Sheet Structured Reading Cards */}
      {activeSheet && (
        <div className="space-y-3">
          {activeSheet.rows.length === 0 ? (
            <div className="rounded-[var(--th-radius-card,12px)] border border-dashed border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-4 py-5 text-center text-[13px] leading-[1.65] text-[var(--th-ink-muted)]">
              「{activeSheet.name}」尚无条目，推进剧情后将自动入账，也可点上方「AI梳理」或「+ 记一条」。
            </div>
          ) : (
            activeSheet.rows.map((row, rIdx) => {
              const rowKey = `${activeSheet.id}:${rIdx}`;
              const isEditing = editingRowKey === rowKey;
              if (isEditing) {
                return (
                  <div
                    key={rowKey}
                    className="rounded-[var(--th-radius-card,12px)] border border-[var(--th-border-strong)] bg-[var(--th-bg-elevated)] p-3.5 space-y-3"
                  >
                    <div className="text-[12.5px] font-semibold text-[var(--th-ink-secondary)]">
                      编辑记录 #{rIdx + 1}
                    </div>
                    {activeSheet.columns.map((col, cIdx) => {
                      const val = editRowDraft[cIdx] ?? "";
                      const useTextarea = val.length > 48 || val.includes("\n") || val.includes("；");
                      return (
                        <label key={cIdx} className="block space-y-1.5">
                          <span className="flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--th-ink-secondary)]">
                            {renderLedgerFieldIcon(col, activeSheet.id)}
                            <span>{col}</span>
                          </span>
                          {useTextarea ? (
                            <textarea
                              rows={3}
                              value={val}
                              onChange={(e) => {
                                const nextVal = e.target.value;
                                setEditRowDraft((prev) => {
                                  const copy = [...prev];
                                  copy[cIdx] = nextVal;
                                  return copy;
                                });
                              }}
                              className="w-full rounded-[var(--th-radius-control,7px)] border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-2.5 py-2 text-[13px] leading-[1.6] text-[var(--th-ink-primary)] focus:border-[var(--th-accent)] focus:outline-none resize-y"
                            />
                          ) : (
                            <input
                              type="text"
                              value={val}
                              onChange={(e) => {
                                const nextVal = e.target.value;
                                setEditRowDraft((prev) => {
                                  const copy = [...prev];
                                  copy[cIdx] = nextVal;
                                  return copy;
                                });
                              }}
                              className="w-full rounded-[var(--th-radius-control,7px)] border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-2.5 py-1.5 text-[13px] leading-[1.55] text-[var(--th-ink-primary)] focus:border-[var(--th-accent)] focus:outline-none"
                            />
                          )}
                        </label>
                      );
                    })}
                    <div className="flex justify-end gap-2 pt-1">
                      <button
                        type="button"
                        onClick={() => setEditingRowKey(null)}
                        className="rounded-[var(--th-radius-control,7px)] border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-3 py-1 text-[12.5px] text-[var(--th-ink-secondary)] hover:bg-[var(--th-bg-hover)] cursor-pointer"
                      >
                        取消
                      </button>
                      <button
                        type="button"
                        onClick={() => saveEditRow(rIdx)}
                        className="rounded-[var(--th-radius-control,7px)] bg-[var(--th-accent)] px-3 py-1 text-[12.5px] font-medium text-[var(--th-accent-ink)] hover:opacity-90 cursor-pointer"
                      >
                        保存
                      </button>
                    </div>
                  </div>
                );
              }

              const title = (row[0] ?? "").trim() || `记录 #${rIdx + 1}`;
              const isMapSheet = activeSheet.id === "tbl_map";
              const visibleFieldIndices: number[] = [];
              for (let cIdx = 1; cIdx < activeSheet.columns.length; cIdx += 1) {
                if (activeSheet.id === "tbl_scene" && cIdx === 1 && row[1]?.trim()) continue;
                if ((row[cIdx] ?? "").trim()) visibleFieldIndices.push(cIdx);
              }

              return (
                <article
                  key={rowKey}
                  className="group rounded-[var(--th-radius-card,12px)] border border-[var(--th-border)] bg-[var(--th-bg-elevated)] p-3.5 space-y-3 transition-colors hover:border-[var(--th-border-strong)] focus-within:border-[var(--th-border-strong)]"
                >
                  {/* Record Header */}
                  <div className="flex items-start justify-between gap-2 pb-2 border-b border-[var(--th-border)]">
                    <div className="min-w-0 flex items-baseline gap-2">
                      <span className="shrink-0 font-mono text-[11.5px] text-[var(--th-ink-muted)]">
                        #{rIdx + 1}
                      </span>
                      <h4 className="font-semibold text-[13.5px] leading-snug text-[var(--th-ink-primary)] break-words">
                        {activeSheet.id === "tbl_scene" && row[1]?.trim()
                          ? `${row[1].trim()} · ${title}`
                          : title}
                      </h4>
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                      <button
                        type="button"
                        onClick={() => startEditRow(rIdx, row)}
                        className="rounded-[var(--th-radius-control,7px)] border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-2.5 py-0.5 text-[12px] font-medium text-[var(--th-ink-secondary)] transition-colors hover:border-[var(--th-border-strong)] hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--th-accent)] cursor-pointer"
                      >
                        编辑
                      </button>
                      <button
                        type="button"
                        onClick={() => deleteRow(rIdx)}
                        className="inline-flex h-6 w-6 items-center justify-center rounded-[var(--th-radius-control,7px)] text-[13px] text-[var(--th-ink-muted)] transition-colors hover:bg-[var(--th-danger-soft)] hover:text-[var(--th-danger)] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--th-danger)] cursor-pointer"
                        title="删除此条"
                        aria-label={`删除 ${title}`}
                      >
                        ×
                      </button>
                    </div>
                  </div>

                  {/* Icon-Led Stacked Vertical Field Sections */}
                  {visibleFieldIndices.length > 0 && (
                    <div className="space-y-3">
                      {visibleFieldIndices.map((cIdx, fieldPos) => {
                        const col = activeSheet.columns[cIdx];
                        const val = (row[cIdx] ?? "").trim();
                        const fieldKey = `${rowKey}:${cIdx}`;
                        const isExpanded = Boolean(expandedFields[fieldKey]);

                        // Render connected map exits as visual path chips
                        if (isMapSheet && cIdx === 2) {
                          const exits = val
                            .split(/[；;、,，\n]+/)
                            .map((s) => s.trim())
                            .filter(Boolean);
                          return (
                            <section
                              key={cIdx}
                              className={fieldPos > 0 ? "border-t border-[var(--th-border)] pt-2.5 space-y-1.5" : "space-y-1.5"}
                            >
                              <div className="flex items-center gap-1.5 text-[12.5px] font-semibold text-[var(--th-ink-secondary)]">
                                {renderLedgerFieldIcon(col, activeSheet.id)}
                                <span>{col}</span>
                              </div>
                              <div className="flex flex-wrap gap-1.5">
                                {exits.map((ex, exIdx) => (
                                  <span
                                    key={exIdx}
                                    className="rounded-md border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-2 py-0.5 text-[12.5px] text-[var(--th-ink-primary)]"
                                  >
                                    → {ex}
                                  </span>
                                ))}
                              </div>
                            </section>
                          );
                        }

                        const items = parseLedgerFieldDisplayItems(val);
                        const isSingleUntaggedProse =
                          items.length === 1 && !items[0].tag;
                        const isLongSingleProse =
                          isSingleUntaggedProse &&
                          items[0].text.length > LONG_FIELD_COLLAPSE_CHARS;
                        const isCollapsibleList =
                          items.length > LONG_FIELD_COLLAPSE_ITEMS;
                        const visibleItems =
                          isCollapsibleList && !isExpanded
                            ? items.slice(0, LONG_FIELD_COLLAPSE_ITEMS)
                            : items;
                        const hiddenCount = items.length - visibleItems.length;

                        return (
                          <section
                            key={cIdx}
                            className={fieldPos > 0 ? "border-t border-[var(--th-border)] pt-2.5 space-y-1.5" : "space-y-1.5"}
                          >
                            <div className="flex items-center justify-between gap-2">
                              <div className="flex min-w-0 items-center gap-1.5 text-[12.5px] font-semibold text-[var(--th-ink-secondary)]">
                                {renderLedgerFieldIcon(col, activeSheet.id)}
                                <span className="truncate">{col}</span>
                              </div>
                              {items.length > 1 && (
                                <span className="shrink-0 font-mono text-[11.5px] tabular-nums text-[var(--th-ink-muted)]">
                                  {items.length} 项
                                </span>
                              )}
                            </div>

                            {isSingleUntaggedProse ? (
                              <div className="text-[13px] leading-[1.68] text-[var(--th-ink-primary)] break-words">
                                <p className="m-0">
                                  {isLongSingleProse && !isExpanded
                                    ? `${items[0].text.slice(0, LONG_FIELD_PREVIEW_CHARS).trimEnd()}…`
                                    : items[0].text}
                                </p>
                                {isLongSingleProse && (
                                  <button
                                    type="button"
                                    onClick={() => toggleFieldExpanded(fieldKey)}
                                    className="mt-1.5 inline-flex items-center gap-1 text-[12px] font-medium text-[var(--th-accent)] hover:underline cursor-pointer"
                                  >
                                    {isExpanded ? "收起 ▴" : "展开全文 ▾"}
                                  </button>
                                )}
                              </div>
                            ) : (
                              <div className="space-y-1.5 text-[13px] leading-[1.68] text-[var(--th-ink-primary)]">
                                {visibleItems.map((item, itemIdx) => {
                                  const pillTheme = item.tag
                                    ? getLedgerPillClasses(item.tone)
                                    : null;
                                  return (
                                    <div
                                      key={itemIdx}
                                      className="flex items-start gap-2"
                                    >
                                      {item.tag && pillTheme ? (
                                        <span
                                          className={`mt-[2px] inline-flex shrink-0 items-center gap-1.5 rounded px-1.5 py-0.5 text-[11.5px] font-medium leading-tight ${pillTheme.pill}`}
                                        >
                                          <span
                                            className={`h-1.5 w-1.5 rounded-full ${pillTheme.dot}`}
                                            aria-hidden="true"
                                          />
                                          {item.tag}
                                        </span>
                                      ) : (
                                        <span
                                          className="mt-[9px] h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--th-border-strong)]"
                                          aria-hidden="true"
                                        />
                                      )}
                                      <span className="min-w-0 flex-1 break-words">
                                        {item.text}
                                      </span>
                                    </div>
                                  );
                                })}
                                {isCollapsibleList && (
                                  <button
                                    type="button"
                                    onClick={() => toggleFieldExpanded(fieldKey)}
                                    className="pt-0.5 inline-flex items-center gap-1 text-[12px] font-medium text-[var(--th-accent)] hover:underline cursor-pointer"
                                  >
                                    {isExpanded
                                      ? "收起 ▴"
                                      : `展开其余 ${hiddenCount} 项 ▾`}
                                  </button>
                                )}
                              </div>
                            )}
                          </section>
                        );
                      })}
                    </div>
                  )}
                </article>
              );
            })
          )}
        </div>
      )}
    </div>
  );
};
