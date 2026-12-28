import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  THEATER_LOREBOOK_POSITION_OPTIONS,
  theaterApi,
  type TheaterCardCopilotProposal,
  type TheaterCardLintReport,
  type TheaterCharacterCard,
  type TheaterLorebookEntry,
  type TheaterLorebookPosition,
  type TheaterRegexPlacement,
  type TheaterRegexScript,
} from "../../Service/theaterApi";
import type { TheaterStageSurfaceTheme } from "../../Sandbox/themeTokens";
import { GrimoireButton, GrimoireCheckbox } from "../Grimoire/GrimoireControls";
import { Select } from "../ui/select";
import { theaterFoley } from "./theaterFoley";
import { confirmTheaterAction } from "./theaterConfirmStore";
import { TheaterLightShadowWidget } from "./renderers/TheaterLightShadowWidget";

export type WorkshopSection =
  | "basic"
  | "greetings"
  | "worldbook"
  | "regex"
  | "cover"
  | "export";

interface CopilotChatTurn {
  id: string;
  role: "user" | "assistant";
  content: string;
  modelUsed?: string;
  proposals?: TheaterCardCopilotProposal[];
  appliedIds?: Record<string, "applied" | "dismissed">;
}

export interface TheaterCardWorkshopProps {
  cards: TheaterCharacterCard[];
  initialCardId?: string | null;
  effectiveProvider?: string;
  effectiveModel?: string;
  onRefreshState: () => Promise<void>;
  onEnsureFullCard?: (cardId: string) => Promise<TheaterCharacterCard | null>;
  onHotPlaytest: (card: TheaterCharacterCard) => Promise<void>;
  onDirtyChange?: (dirty: boolean) => void;
  onClose: () => void;
}

const WORKSHOP_REGEX_PLACEMENT_OPTIONS: ReadonlyArray<{
  value: TheaterRegexPlacement;
  label: string;
}> = [
  { value: "user_input", label: "用户输入" },
  { value: "ai_output", label: "AI 输出" },
  { value: "slash_command", label: "斜杠命令" },
  { value: "prompt_only", label: "历史上下文" },
  { value: "world_info", label: "世界书" },
  { value: "reasoning", label: "思维链" },
];

const LIGHT_FRONTEND_TEMPLATES: Array<{
  id: string;
  label: string;
  sample: string;
  script: Omit<TheaterRegexScript, "id">;
}> = [
  {
    id: "tpl_sms",
    label: "手机短信气泡",
    sample: "<sms>林安：今晚早点回来，顺路带两杯热可可。</sms>",
    script: {
      name: "轻前端 · 手机短信气泡",
      enabled: true,
      findRegex: "/<sms>([\\s\\S]*?)<\\/sms>/g",
      replaceString: `<style>.el-sms{max-width:440px;margin:8px 0;padding:10px 14px;border-radius:14px 14px 14px 4px;border:1px solid color-mix(in srgb,var(--SmartThemeBorderColor,#C5A265) 60%,transparent);background:color-mix(in srgb,var(--SmartThemeBlurTintColor,#F7EFE0) 92%,transparent);color:var(--SmartThemeBodyColor,#2F2418);font-size:13.5px;line-height:1.65;box-shadow:0 3px 10px rgba(0,0,0,0.06)}.el-sms-tag{font-size:10px;opacity:.65;letter-spacing:.08em;margin-bottom:3px;text-transform:uppercase}</style><div class="el-sms"><div class="el-sms-tag">MESSAGE · 通讯消息</div><div>$1</div></div>`,
      placement: ["ai_output"],
      markdownOnly: true,
      promptOnly: false,
      runOnEdit: false,
    },
  },
  {
    id: "tpl_letter",
    label: "书信便笺卡片",
    sample: "<letter>致亲爱的旅人：\n子夜钟声敲响前，请务必携带星尘胸针赴约。</letter>",
    script: {
      name: "轻前端 · 书信便笺",
      enabled: true,
      findRegex: "/<letter>([\\s\\S]*?)<\\/letter>/g",
      replaceString: `<style>.el-ltr{margin:10px 0;padding:14px 18px;border-left:3px solid var(--SmartThemeQuoteColor,#8E3535);border-radius:4px 10px 10px 4px;background:color-mix(in srgb,var(--SmartThemeBlurTintColor,#FAF3E3) 88%,transparent);color:var(--SmartThemeBodyColor,#2F2418);font-family:Georgia,serif;white-space:pre-wrap;line-height:1.8}.el-ltr-hd{font-size:11px;opacity:.7;margin-bottom:6px;letter-spacing:.12em}</style><div class="el-ltr"><div class="el-ltr-hd">✦ 手写书笺</div>$1</div>`,
      placement: ["ai_output"],
      markdownOnly: true,
      promptOnly: false,
      runOnEdit: false,
    },
  },
  {
    id: "tpl_hud",
    label: "紧凑状态徽章条",
    sample: "<hud>地点：雾港灯塔顶层 | 好感：62/100 | 状态：微雨警觉</hud>",
    script: {
      name: "轻前端 · 紧凑状态徽章",
      enabled: true,
      findRegex: "/<hud>([\\s\\S]*?)<\\/hud>/g",
      replaceString: `<style>.el-hud{display:inline-flex;flex-wrap:wrap;gap:6px;margin:6px 0;padding:6px 12px;border-radius:999px;border:1px solid color-mix(in srgb,var(--SmartThemeBorderColor,#C5A265) 55%,transparent);background:color-mix(in srgb,var(--SmartThemeBlurTintColor,#F4EAD6) 90%,transparent);color:var(--SmartThemeBodyColor,#3B2C1D);font-size:12px;letter-spacing:.03em}</style><div class="el-hud">✦ $1</div>`,
      placement: ["ai_output"],
      markdownOnly: true,
      promptOnly: false,
      runOnEdit: false,
    },
  },
];

function createBlankCardDraft(): TheaterCharacterCard {
  return {
    id: "",
    name: "未命名角色卡",
    characterVersion: "1.0.0",
    sourceUpdateUrl: null,
    description: "",
    personality: "",
    scenario: "",
    firstMes: "",
    mesExample: "",
    systemPrompt: "",
    creatorNotes: "",
    postHistoryInstructions: "",
    alternateGreetings: [],
    tags: [],
    visualKind: "card_avatar",
    avatarPath: null,
    expressionSprites: {},
    voiceBinding: null,
    memoryScope: "isolated",
    lorebook: [],
    linkedWorldbooks: [],
    regexScripts: [],
  };
}

function createBlankLoreEntry(idx: number): TheaterLorebookEntry {
  return {
    id: `lore_${Date.now().toString(36)}_${idx}`,
    name: `新世界书词条 ${idx + 1}`,
    keys: [],
    secondaryKeys: [],
    content: "",
    priority: 10,
    order: 100 + idx,
    position: "after_char",
    depth: 4,
    role: "system",
    enabled: true,
    constant: false,
    selective: false,
    useRegex: false,
    recursive: true,
    preventRecursion: false,
    caseSensitive: false,
    matchWholeWords: false,
    scanDepth: null,
  };
}

function triggerBrowserDownload(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function base64ToBlob(b64: string, mimeType: string): Blob {
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return new Blob([bytes], { type: mimeType });
}

function renderRegexSamplePreview(script: TheaterRegexScript, sample: string): string {
  if (!script.findRegex.trim() || !sample.trim()) return script.replaceString || "";
  try {
    const raw = script.findRegex.trim();
    let re: RegExp;
    if (raw.startsWith("/") && raw.lastIndexOf("/") > 0) {
      const last = raw.lastIndexOf("/");
      const pattern = raw.slice(1, last);
      const flags = raw.slice(last + 1).replace(/[^gimsuyd]/g, "") || "g";
      re = new RegExp(pattern, flags);
    } else {
      re = new RegExp(raw, "g");
    }
    return sample.replace(re, script.replaceString);
  } catch {
    return `<div style="color:#8E3535;font-size:12px">正则语法有误，暂时无法预览。</div>`;
  }
}

export const TheaterCardWorkshop: React.FC<TheaterCardWorkshopProps> = ({
  cards,
  initialCardId,
  effectiveProvider,
  effectiveModel,
  onRefreshState,
  onEnsureFullCard,
  onHotPlaytest,
  onDirtyChange,
  onClose,
}) => {
  const initialCard = useMemo(() => {
    if (initialCardId) {
      const found = cards.find((c) => c.id === initialCardId);
      if (found) return found;
    }
    return cards[0] ?? createBlankCardDraft();
  }, [cards, initialCardId]);

  const [draft, setDraft] = useState<TheaterCharacterCard>(() =>
    JSON.parse(JSON.stringify(initialCard)),
  );
  const [dirty, setDirty] = useState(false);
  const dirtyRef = useRef(false);
  const cardLoadSeqRef = useRef(0);
  const [hydratingCardId, setHydratingCardId] = useState<string | null>(
    initialCard.isSummary && initialCard.id ? initialCard.id : null,
  );
  const isHydrating = Boolean(draft.isSummary || hydratingCardId);
  const hydratingRef = useRef(isHydrating);
  hydratingRef.current = isHydrating;
  const [section, setSection] = useState<WorkshopSection>("basic");
  const [saving, setSaving] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [playtesting, setPlaytesting] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [lintReport, setLintReport] = useState<TheaterCardLintReport | null>(null);

  // Sub-editor selection state
  const [selectedLoreId, setSelectedLoreId] = useState<string>(
    initialCard.lorebook[0]?.id ?? "",
  );
  const [selectedRegexId, setSelectedRegexId] = useState<string>(
    initialCard.regexScripts?.[0]?.id ?? "",
  );
  const [regexPreviewSample, setRegexPreviewSample] = useState<string>(
    LIGHT_FRONTEND_TEMPLATES[0].sample,
  );
  const [previewStageTheme, setPreviewStageTheme] =
    useState<TheaterStageSurfaceTheme>("parchment");

  // Cover upload / AI cover gen
  const [pendingAvatarB64, setPendingAvatarB64] = useState<string | null>(null);
  const [coverPromptDraft, setCoverPromptDraft] = useState("");

  useEffect(() => {
    if (!draft.id || !draft.isSummary) return;
    let cancelled = false;
    const seq = ++cardLoadSeqRef.current;
    setHydratingCardId(draft.id);
    const fetcher = onEnsureFullCard
      ? onEnsureFullCard(draft.id)
      : theaterApi.getCard(draft.id).catch(() => null);
    void fetcher
      .then((full) => {
        if (cancelled || seq !== cardLoadSeqRef.current || dirtyRef.current || !full || full.isSummary) {
          return;
        }
        setDraft(JSON.parse(JSON.stringify(full)));
        setSelectedLoreId(full.lorebook[0]?.id ?? "");
        setSelectedRegexId(full.regexScripts?.[0]?.id ?? "");
      })
      .finally(() => {
        if (!cancelled && seq === cardLoadSeqRef.current) {
          setHydratingCardId(null);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [draft.id, draft.isSummary, onEnsureFullCard]);
  const [generatingCover, setGeneratingCover] = useState(false);
  const coverFileRef = useRef<HTMLInputElement | null>(null);

  // Local material import & external workspace directory interop
  const [materialFileName, setMaterialFileName] = useState<string | null>(null);
  const [materialText, setMaterialText] = useState<string>("");
  const materialFileRef = useRef<HTMLInputElement | null>(null);
  const [workspaceDir, setWorkspaceDir] = useState<string>("");
  const [syncingWorkspace, setSyncingWorkspace] = useState(false);

  // AI Card Copilot chat state
  const [copilotTurns, setCopilotTurns] = useState<CopilotChatTurn[]>([
    {
      id: "welcome",
      role: "assistant",
      content:
        "欢迎来到写卡工坊。你可以直接口述角色/世界观想法、导入本地设定素材，或者点左侧字段旁的「✦ AI 助手」按钮；所有改动都会先生成可审阅提案，点「采纳写入」才会修改你的草稿。",
    },
  ]);
  const [copilotInput, setCopilotInput] = useState("");
  const [copilotBusy, setCopilotBusy] = useState(false);
  const mainScrollRef = useRef<HTMLElement | null>(null);
  const copilotScrollRef = useRef<HTMLDivElement | null>(null);

  const flashNotice = useCallback((msg: string) => {
    setNotice(msg);
  }, []);

  useEffect(() => {
    if (!notice) return;
    const t = window.setTimeout(() => setNotice(null), 4200);
    return () => window.clearTimeout(t);
  }, [notice]);

  const mutateDraft = useCallback(
    (updater: (prev: TheaterCharacterCard) => TheaterCharacterCard) => {
      if (hydratingRef.current) return;
      setDraft((prev) => {
        if (prev.isSummary) return prev;
        return updater(prev);
      });
      dirtyRef.current = true;
      setDirty(true);
    },
    [],
  );

  // Debounced real-BPE Token budget & static lint
  useEffect(() => {
    if (draft.isSummary || hydratingCardId) {
      setLintReport(null);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void theaterApi
        .lintCard(draft)
        .then((res) => {
          if (!cancelled) setLintReport(res);
        })
        .catch(() => {
          // ignore transient lint failure
        });
    }, 320);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [draft, hydratingCardId]);

  useEffect(() => {
    if (copilotScrollRef.current) {
      copilotScrollRef.current.scrollTop = copilotScrollRef.current.scrollHeight;
    }
  }, [copilotTurns]);

  useEffect(() => {
    if (mainScrollRef.current) {
      mainScrollRef.current.scrollTop = 0;
    }
  }, [section, draft.id]);

  const loadCardIntoEditor = (card: TheaterCharacterCard) => {
    cardLoadSeqRef.current += 1;
    dirtyRef.current = false;
    setHydratingCardId(card.isSummary && card.id ? card.id : null);
    setDraft(JSON.parse(JSON.stringify(card)));
    setPendingAvatarB64(null);
    setDirty(false);
    setSelectedLoreId(card.lorebook[0]?.id ?? "");
    setSelectedRegexId(card.regexScripts?.[0]?.id ?? "");
  };

  useEffect(() => {
    dirtyRef.current = dirty;
    onDirtyChange?.(dirty);
    return () => {
      onDirtyChange?.(false);
    };
  }, [dirty, onDirtyChange]);

  const confirmDiscardIfDirty = async (actionDesc: string): Promise<boolean> => {
    if (!dirty) return true;
    return confirmTheaterAction({
      title: "放弃草稿修改？",
      message: `当前草稿有未保存的修改，确定放弃修改并${actionDesc}吗？`,
      confirmLabel: "确定放弃",
      cancelLabel: "继续编辑",
    });
  };

  const handleRequestClose = () => {
    void confirmDiscardIfDirty("返回正页").then((ok) => {
      if (ok) onClose();
    });
  };

  const handleNewBlankCard = () => {
    void confirmDiscardIfDirty("新建空白角色卡").then((ok) => {
      if (!ok) return;
      theaterFoley.playClick("brass");
      const blank = createBlankCardDraft();
      loadCardIntoEditor(blank);
      setSection("basic");
      setDirty(true);
      flashNotice("已新建空白角色卡草稿");
    });
  };

  const handleDuplicateCurrent = async () => {
    if (draft.isSummary || hydratingRef.current) {
      flashNotice("角色卡完整数据正在加载中，请稍候再复刻");
      return;
    }
    if (!draft.id) {
      flashNotice("当前是尚未保存的新草稿，直接编辑即可");
      return;
    }
    if (!(await confirmDiscardIfDirty("复刻当前角色卡为二创草稿"))) return;
    theaterFoley.playClick("brass");
    setSaving(true);
    try {
      const cloned = await theaterApi.duplicateCard(draft.id);
      await onRefreshState();
      loadCardIntoEditor(cloned);
      flashNotice(`已复刻生成二创草稿「${cloned.name}」`);
    } catch (err) {
      flashNotice(`复刻角色卡失败：${String(err)}`);
    } finally {
      setSaving(false);
    }
  };

  const handleSaveDraft = async (): Promise<TheaterCharacterCard | null> => {
    if (draft.isSummary || hydratingRef.current) {
      flashNotice("角色卡完整数据正在加载中，请稍候再保存");
      return null;
    }
    if (!draft.name.trim()) {
      flashNotice("请先填写角色卡名称");
      setSection("basic");
      return null;
    }
    setSaving(true);
    try {
      const saved = await theaterApi.saveCard(draft, pendingAvatarB64);
      setDraft(JSON.parse(JSON.stringify(saved)));
      setPendingAvatarB64(null);
      setDirty(false);
      await onRefreshState();
      theaterFoley.playWaxSeal();
      flashNotice(`已保存角色卡「${saved.name}」`);
      return saved;
    } catch (err) {
      flashNotice(`保存失败：${String(err)}`);
      return null;
    } finally {
      setSaving(false);
    }
  };

  const handleHotPlaytestClick = async () => {
    if (draft.isSummary || hydratingRef.current) {
      flashNotice("角色卡完整数据正在加载中，请稍候再试玩");
      return;
    }
    setPlaytesting(true);
    try {
      const saved = dirty || !draft.id ? await handleSaveDraft() : draft;
      if (!saved) return;
      await onHotPlaytest(saved);
    } finally {
      setPlaytesting(false);
    }
  };

  const handleExport = async (format: "png" | "json_v3" | "json_v2") => {
    if (draft.isSummary || hydratingRef.current) {
      flashNotice("角色卡完整数据正在加载中，请稍候再导出");
      return;
    }
    setExporting(true);
    theaterFoley.playClick("brass");
    try {
      let targetCard = draft;
      if (dirty) {
        const saved = await handleSaveDraft();
        if (!saved) return;
        targetCard = saved;
      }
      const res = await theaterApi.exportCard(targetCard, format);
      if (res.base64) {
        triggerBrowserDownload(base64ToBlob(res.base64, res.mimeType), res.filename);
      } else if (res.text) {
        triggerBrowserDownload(new Blob([res.text], { type: res.mimeType }), res.filename);
      }
      flashNotice(`已导出 ${res.filename}（标准酒馆 V2/V3 兼容格式）`);
    } catch (err) {
      flashNotice(`导出失败：${String(err)}`);
    } finally {
      setExporting(false);
    }
  };

  const handleSendCopilot = async (overrideMessage?: string) => {
    const msg = (overrideMessage ?? copilotInput).trim();
    if (!msg || copilotBusy || hydratingRef.current) return;
    theaterFoley.playClick("soft");
    if (!overrideMessage) setCopilotInput("");

    const userTurn: CopilotChatTurn = {
      id: `u_${Date.now()}`,
      role: "user",
      content: materialFileName ? `[附带素材：${materialFileName}]\n${msg}` : msg,
    };
    const historyPayload = copilotTurns
      .filter((t) => t.id !== "welcome")
      .slice(-8)
      .map((t) => ({ role: t.role, content: t.content }));
    setCopilotTurns((prev) => [...prev, userTurn]);
    setCopilotBusy(true);
    try {
      const res = await theaterApi.copilotChat({
        card: draft,
        history: historyPayload,
        message: msg,
        materialExcerpt: materialText.trim() || null,
        providerOverride: effectiveProvider || null,
        modelOverride: effectiveModel || null,
      });
      const assistantTurn: CopilotChatTurn = {
        id: `a_${Date.now()}`,
        role: "assistant",
        content: res.reply,
        modelUsed: res.modelUsed,
        proposals: res.proposals,
        appliedIds: {},
      };
      setCopilotTurns((prev) => [...prev, assistantTurn]);
      theaterFoley.playClick("brass");
    } catch (err) {
      setCopilotTurns((prev) => [
        ...prev,
        {
          id: `err_${Date.now()}`,
          role: "assistant",
          content: `写卡助手调用失败：${String(err)}`,
        },
      ]);
    } finally {
      setCopilotBusy(false);
    }
  };

  const applyProposalToDraft = useCallback(
    (proposal: TheaterCardCopilotProposal) => {
      let nextSelectedLoreId: string | null = null;
      let nextSelectedRegexId: string | null = null;
      mutateDraft((prev) => {
        const next: TheaterCharacterCard = JSON.parse(JSON.stringify(prev));
        switch (proposal.op) {
          case "set_field": {
            const val = proposal.value ?? "";
            switch (proposal.field) {
              case "name":
                next.name = val;
                break;
              case "description":
                next.description = val;
                break;
              case "personality":
                next.personality = val;
                break;
              case "scenario":
                next.scenario = val;
                break;
              case "firstMes":
              case "first_mes":
                next.firstMes = val;
                break;
              case "mesExample":
              case "mes_example":
                next.mesExample = val;
                break;
              case "systemPrompt":
              case "system_prompt":
                next.systemPrompt = val;
                break;
              case "postHistoryInstructions":
              case "post_history_instructions":
                next.postHistoryInstructions = val;
                break;
              case "creatorNotes":
              case "creator_notes":
                next.creatorNotes = val;
                break;
              case "characterVersion":
              case "character_version":
                next.characterVersion = val;
                break;
            }
            break;
          }
          case "set_tags": {
            if (Array.isArray(proposal.tags)) {
              next.tags = proposal.tags.filter(Boolean);
            }
            break;
          }
          case "add_greeting": {
            const val = (proposal.value ?? "").trim();
            if (val) {
              if (!next.firstMes.trim()) {
                next.firstMes = val;
              } else {
                next.alternateGreetings = [...(next.alternateGreetings ?? []), val];
              }
            }
            break;
          }
          case "update_greeting": {
            const val = proposal.value ?? "";
            const idx = proposal.index ?? 0;
            const list = [...(next.alternateGreetings ?? [])];
            if (idx >= 0 && idx < list.length) {
              list[idx] = val;
            } else {
              list.push(val);
            }
            next.alternateGreetings = list;
            break;
          }
          case "upsert_lorebook": {
            const raw = proposal.lorebookEntry;
            if (raw) {
              const id =
                raw.id?.trim() ||
                `lore_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
              const existingIdx = next.lorebook.findIndex(
                (e) => e.id === id || (raw.name && e.name === raw.name),
              );
              const base =
                existingIdx >= 0
                  ? next.lorebook[existingIdx]
                  : createBlankLoreEntry(next.lorebook.length);
              const merged: TheaterLorebookEntry = {
                ...base,
                id: existingIdx >= 0 ? base.id : id,
                name: raw.name ?? base.name,
                keys: Array.isArray(raw.keys) ? raw.keys : base.keys,
                secondaryKeys: Array.isArray(raw.secondaryKeys)
                  ? raw.secondaryKeys
                  : base.secondaryKeys,
                content: raw.content ?? base.content,
                constant: typeof raw.constant === "boolean" ? raw.constant : base.constant,
                position: (raw.position as TheaterLorebookPosition) ?? base.position,
                depth: typeof raw.depth === "number" ? raw.depth : base.depth,
                order: typeof raw.order === "number" ? raw.order : base.order,
                outletName:
                  raw.outletName !== undefined ? raw.outletName : base.outletName,
                delayUntilRecursion:
                  raw.delayUntilRecursion !== undefined
                    ? raw.delayUntilRecursion
                    : base.delayUntilRecursion,
                enabled: typeof raw.enabled === "boolean" ? raw.enabled : true,
              };
              if (existingIdx >= 0) {
                next.lorebook[existingIdx] = merged;
              } else {
                next.lorebook.push(merged);
              }
              nextSelectedLoreId = merged.id;
            }
            break;
          }
          case "delete_lorebook": {
            if (proposal.targetId) {
              next.lorebook = next.lorebook.filter((e) => e.id !== proposal.targetId);
            }
            break;
          }
          case "upsert_regex": {
            const raw = proposal.regexScript;
            if (raw) {
              const list = [...(next.regexScripts ?? [])];
              const id =
                raw.id?.trim() ||
                `rx_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
              const existingIdx = list.findIndex(
                (r) => r.id === id || (raw.name && r.name === raw.name),
              );
              const existing = existingIdx >= 0 ? list[existingIdx] : undefined;
              const merged: TheaterRegexScript = {
                ...(existing ?? {}),
                id: existing ? existing.id : id,
                name: raw.name ?? existing?.name ?? "新轻前端组件",
                enabled: raw.enabled ?? existing?.enabled ?? true,
                findRegex: raw.findRegex ?? existing?.findRegex ?? "",
                replaceString: raw.replaceString ?? existing?.replaceString ?? "",
                placement: raw.placement ?? existing?.placement ?? ["ai_output"],
                markdownOnly: raw.markdownOnly ?? existing?.markdownOnly ?? true,
                promptOnly: raw.promptOnly ?? existing?.promptOnly ?? false,
                runOnEdit: raw.runOnEdit ?? existing?.runOnEdit ?? false,
              };
              if (existingIdx >= 0) {
                list[existingIdx] = merged;
              } else {
                list.push(merged);
              }
              next.regexScripts = list;
              nextSelectedRegexId = merged.id;
            }
            break;
          }
        }
        return next;
      });
      if (nextSelectedLoreId) setSelectedLoreId(nextSelectedLoreId);
      if (nextSelectedRegexId) setSelectedRegexId(nextSelectedRegexId);
    },
    [mutateDraft],
  );

  const handleAdoptProposal = (turnId: string, proposal: TheaterCardCopilotProposal) => {
    if (hydratingRef.current) {
      flashNotice("角色卡完整数据正在加载中，请稍候再采纳提案");
      return;
    }
    theaterFoley.playClick("brass");
    applyProposalToDraft(proposal);
    setCopilotTurns((prev) =>
      prev.map((t) =>
        t.id === turnId
          ? { ...t, appliedIds: { ...(t.appliedIds ?? {}), [proposal.id]: "applied" } }
          : t,
      ),
    );
    flashNotice(`已采纳：${proposal.summary}`);
  };

  const handleDismissProposal = (turnId: string, proposalId: string) => {
    theaterFoley.playClick("soft");
    setCopilotTurns((prev) =>
      prev.map((t) =>
        t.id === turnId
          ? { ...t, appliedIds: { ...(t.appliedIds ?? {}), [proposalId]: "dismissed" } }
          : t,
      ),
    );
  };

  const handleAdoptAllProposals = (turn: CopilotChatTurn) => {
    if (hydratingRef.current) {
      flashNotice("角色卡完整数据正在加载中，请稍候再采纳提案");
      return;
    }
    if (!turn.proposals?.length) return;
    theaterFoley.playWaxSeal();
    const nextApplied: Record<string, "applied" | "dismissed"> = { ...(turn.appliedIds ?? {}) };
    let count = 0;
    for (const p of turn.proposals) {
      if (nextApplied[p.id]) continue;
      applyProposalToDraft(p);
      nextApplied[p.id] = "applied";
      count += 1;
    }
    setCopilotTurns((prev) =>
      prev.map((t) => (t.id === turn.id ? { ...t, appliedIds: nextApplied } : t)),
    );
    if (count > 0) flashNotice(`已一次性采纳 ${count} 条提案至草稿`);
  };

  const handleUploadCoverFile = (file: File) => {
    if (hydratingRef.current) {
      flashNotice("角色卡完整数据正在加载中，请稍候再上传封面");
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string" && !hydratingRef.current) {
        setPendingAvatarB64(reader.result);
        dirtyRef.current = true;
        setDirty(true);
        flashNotice(`已载入封面预览「${file.name}」，点击保存草稿后生效`);
      }
    };
    reader.readAsDataURL(file);
  };

  const handleUploadMaterialFile = (file: File) => {
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        setMaterialFileName(file.name);
        setMaterialText(reader.result);
        flashNotice(`已挂载参考素材「${file.name}」（${reader.result.length} 字），可在右侧让 AI 提炼为设定与世界书`);
      }
    };
    reader.readAsText(file, "utf-8");
  };

  const handleGenerateCover = async () => {
    if (draft.isSummary || hydratingRef.current) {
      flashNotice("角色卡完整数据正在加载中，请稍候再生成封面");
      return;
    }
    const prompt =
      coverPromptDraft.trim() ||
      `anime visual novel character portrait, ${draft.name}, ${draft.description.slice(0, 260)}, detailed lighting, high quality illustration`;
    setGeneratingCover(true);
    theaterFoley.playClick("brass");
    try {
      const saved = dirty || !draft.id ? await handleSaveDraft() : draft;
      if (!saved) return;
      const res = await theaterApi.generateCardCover(saved.id, prompt);
      setDraft(JSON.parse(JSON.stringify(res.card)));
      setPendingAvatarB64(null);
      await onRefreshState();
      flashNotice("已生成并绑定专属封面立绘");
    } catch (err) {
      flashNotice(`封面生成失败：${String(err)}`);
    } finally {
      setGeneratingCover(false);
    }
  };

  const handleExportWorkspace = async () => {
    if (draft.isSummary || hydratingRef.current) {
      flashNotice("角色卡完整数据正在加载中，请稍候再导出");
      return;
    }
    if (!workspaceDir.trim()) {
      flashNotice("请填写本地工程目录路径（如 E:/MyCards/my-world）");
      return;
    }
    setSyncingWorkspace(true);
    try {
      let target = draft;
      if (dirty) {
        const saved = await handleSaveDraft();
        if (!saved) return;
        target = saved;
      }
      const res = await theaterApi.exportCardWorkspace(target, workspaceDir.trim());
      flashNotice(
        `已导出源码目录（共 ${res.filesWritten} 个文件：${res.lorebookFiles} 条世界书 + ${res.greetingFiles} 条开场白）`,
      );
    } catch (err) {
      flashNotice(`导出源码目录失败：${String(err)}`);
    } finally {
      setSyncingWorkspace(false);
    }
  };

  const handleImportWorkspace = async () => {
    if (!workspaceDir.trim()) {
      flashNotice("请填写包含 card.json 的本地工程目录路径");
      return;
    }
    setSyncingWorkspace(true);
    try {
      const loaded = await theaterApi.importCardWorkspace(
        workspaceDir.trim(),
        draft.id || null,
      );
      await onRefreshState();
      loadCardIntoEditor(loaded);
      flashNotice(`已从源码目录热重载角色卡「${loaded.name}」`);
    } catch (err) {
      flashNotice(`热重载源码目录失败：${String(err)}`);
    } finally {
      setSyncingWorkspace(false);
    }
  };

  const selectedLore =
    draft.lorebook.find((e) => e.id === selectedLoreId) ?? draft.lorebook[0] ?? null;
  const selectedRegex =
    (draft.regexScripts ?? []).find((r) => r.id === selectedRegexId) ??
    (draft.regexScripts ?? [])[0] ??
    null;

  const coverPreviewUrl = pendingAvatarB64
    ? pendingAvatarB64
    : draft.avatarPath
      ? convertFileSrc(draft.avatarPath)
      : null;

  const alwaysOnTokens = lintReport?.tokenBudget.alwaysOnTotal ?? 0;
  const budgetPct = Math.min(100, Math.round((alwaysOnTokens / 6000) * 100));
  const budgetColor =
    alwaysOnTokens > 8000 ? "#963434" : alwaysOnTokens > 4000 ? "#B07A28" : "#2E6A4E";

  const inputCls =
    "w-full rounded-[7px] border border-[#D4C2A2] bg-[#FFFDF8] px-3 py-1.5 text-[13px] text-[#2F2418] focus:border-[#8E3535] focus:outline-none";
  const textareaCls =
    "w-full rounded-[8px] border border-[#D4C2A2] bg-[#FFFDF8] px-3 py-2 text-[13px] leading-[1.72] text-[#2F2418] focus:border-[#8E3535] focus:outline-none resize-y select-text";

  return (
    <div
      className="parchment-page theater-subpanel flex h-full w-full flex-col overflow-hidden rounded-2xl border border-[#C5A265]/65 text-[#2F231D] select-none"
      style={{
        fontFamily: '"LXGW WenKai", "Noto Serif SC", Georgia, serif',
      }}
    >
      {/* Hidden File Pickers */}
      <input
        ref={coverFileRef}
        type="file"
        accept="image/png,image/jpeg,image/webp"
        className="hidden"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) handleUploadCoverFile(f);
          e.target.value = "";
        }}
      />
      <input
        ref={materialFileRef}
        type="file"
        accept=".txt,.md,.markdown,.json,text/plain"
        className="hidden"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) handleUploadMaterialFile(f);
          e.target.value = "";
        }}
      />

      {/* Top Workshop Bar */}
      <header className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-b border-[#DCCAA8] bg-[#F3E8D3]/88 px-4 py-2.5">
        <div className="flex flex-wrap items-center gap-2.5 min-w-0">
          <div className="flex items-baseline gap-2 shrink-0">
            <span className="text-[16px] font-semibold tracking-[0.06em] text-[#2B2015]">
              写卡工坊
            </span>
            <span className="hidden xl:inline text-[12px] text-[#8E7858]">
              创作 · 预览 · 热试玩 · 导出
            </span>
          </div>

          <Select
            tone="auto"
            size="sm"
            aria-label="选择正在编辑的角色卡"
            value={draft.id || "__new__"}
            onChange={(id) => {
              if (id === "__new__" || id === draft.id) return;
              const found = cards.find((c) => c.id === id);
              if (!found) return;
              void confirmDiscardIfDirty(`切换到「${found.name}」`).then((ok) => {
                if (!ok) return;
                if (found.isSummary) {
                  const seq = ++cardLoadSeqRef.current;
                  setHydratingCardId(found.id);
                  const fetcher = onEnsureFullCard
                    ? onEnsureFullCard(found.id)
                    : theaterApi.getCard(found.id).catch(() => null);
                  void fetcher
                    .then((full) => {
                      if (seq !== cardLoadSeqRef.current) return;
                      if (full && !full.isSummary) {
                        loadCardIntoEditor(full);
                      } else {
                        setHydratingCardId(null);
                        flashNotice(`加载角色卡「${found.name}」完整内容失败，请重试`);
                      }
                    })
                    .catch(() => {
                      if (seq !== cardLoadSeqRef.current) return;
                      setHydratingCardId(null);
                      flashNotice(`加载角色卡「${found.name}」完整内容失败，请重试`);
                    });
                } else {
                  loadCardIntoEditor(found);
                }
              });
            }}
            className="w-auto min-w-[160px] max-w-[230px]"
            options={[
              ...(!draft.id ? [{ value: "__new__", label: `（新草稿）${draft.name}` }] : []),
              ...cards.map((c) => ({ value: c.id, label: c.name })),
            ]}
          />

          <span aria-hidden="true" className="hidden sm:block h-4 w-px bg-[#D4C09B]" />

          <div className="flex flex-wrap items-center gap-2">
            <GrimoireButton variant="parchment" size="xs" onClick={handleNewBlankCard}>
              + 新建卡
            </GrimoireButton>
            <GrimoireButton
              variant="parchment"
              size="xs"
              disabled={saving || isHydrating || !draft.id}
              onClick={() => void handleDuplicateCurrent()}
              title="复制当前角色卡为独立草稿用于二创改写"
            >
              复刻二创
            </GrimoireButton>
            <GrimoireButton
              variant="parchment"
              size="xs"
              onClick={() => materialFileRef.current?.click()}
              title="导入本地 .txt / .md 设定或大纲素材供右侧 AI 助手提炼成卡"
            >
              导入素材
            </GrimoireButton>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {notice && (
            <span className="max-w-[280px] truncate rounded-[6px] border border-[#D4B98C] bg-[#FDF6E7] px-2.5 py-1 text-[12px] text-[#7A3528]">
              {notice}
            </span>
          )}
          <GrimoireButton
            variant={dirty ? "seal" : "parchment"}
            size="xs"
            disabled={saving || isHydrating}
            onClick={() => void handleSaveDraft()}
          >
            {isHydrating ? "加载完整卡中…" : saving ? "保存中…" : dirty ? "● 保存草稿" : "已保存"}
          </GrimoireButton>
          <GrimoireButton
            variant="seal"
            size="xs"
            disabled={playtesting || saving || isHydrating}
            onClick={() => void handleHotPlaytestClick()}
            title="保存草稿并立刻在剧场中开启新篇章试玩测试"
          >
            {playtesting ? "拉起试玩…" : "▶ 一键热试玩"}
          </GrimoireButton>
          <span aria-hidden="true" className="hidden sm:block h-4 w-px bg-[#D4C09B]" />
          <GrimoireButton
            variant="parchment"
            size="xs"
            disabled={exporting || isHydrating}
            onClick={() => void handleExport("png")}
            title="导出含 V2 + V3 元数据的标准酒馆 PNG 角色卡"
          >
            导出 PNG
          </GrimoireButton>
          <GrimoireButton variant="parchment" size="xs" onClick={handleRequestClose}>
            返回正页
          </GrimoireButton>
        </div>
      </header>

      {/* Main 3-Column Studio */}
      <div className="grid min-h-0 flex-1 grid-cols-1 overflow-hidden lg:grid-cols-[232px_minmax(0,1fr)_360px]">
        {/* Left Column: 6 Sections + Real-BPE Token Meter */}
        <aside className="flex min-h-0 flex-col justify-between border-r border-[#DFCEA9] bg-[#F7EEDD]/65 p-3 overflow-y-auto">
          <nav className="space-y-1.5">
            {(
              [
                ["basic", "基础设定", "角色核心与背景"],
                ["greetings", `开场白 (${1 + (draft.alternateGreetings?.length ?? 0)})`, "主开局与多备用开场"],
                ["worldbook", `世界书 (${draft.lorebook.length})`, "蓝灯常驻与绿灯触发"],
                ["regex", `正则与轻前端 (${draft.regexScripts?.length ?? 0})`, "HTML+CSS 模板与实时预览"],
                ["cover", "立绘与封面", "上传或 AI 生成卡面"],
                [
                  "export",
                  "体检与导出",
                  lintReport
                    ? lintReport.errorCount > 0
                      ? `${lintReport.errorCount} 报错 · ${lintReport.warnCount} 警告`
                      : lintReport.warnCount > 0
                        ? `${lintReport.warnCount} 项建议`
                        : "体检通过 · 可导出"
                    : "V2/V3 PNG & 目录同步",
                ],
              ] as Array<[WorkshopSection, string, string]>
            ).map(([key, label, sub]) => {
              const active = section === key;
              return (
                <button
                  key={key}
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setSection(key);
                  }}
                  className={`w-full rounded-[8px] border px-3 py-2.5 text-left transition-colors cursor-pointer ${
                    active
                      ? "border-[#9E3B49]/55 bg-[#F4E3D7]/85 text-[#7A2A34] shadow-xs"
                      : "border-transparent text-[#4B3A29] hover:border-[#D8C5A0] hover:bg-[#FBF6EA]"
                  }`}
                >
                  <div className="flex items-center justify-between text-[13px] font-medium">
                    <span>{label}</span>
                    {key === "export" && lintReport && lintReport.errorCount > 0 && (
                      <span className="rounded-full bg-[#963434] px-1.5 py-0.5 font-mono text-[12px] leading-none text-white">
                        {lintReport.errorCount}
                      </span>
                    )}
                  </div>
                  <div className="mt-0.5 truncate text-[12px] text-[#836E55]">{sub}</div>
                </button>
              );
            })}
          </nav>

          {/* Real BPE Token Budget Gauge */}
          <div className="mt-3.5 rounded-[9px] border border-[#D8C5A0] bg-[#FBF6EB] p-3 text-[12px]">
            <div className="mb-1.5 flex items-center justify-between">
              <span className="font-semibold text-[#3B2C1D]">开局常驻预算</span>
              <span className="font-mono font-semibold" style={{ color: budgetColor }}>
                {alwaysOnTokens} tok
              </span>
            </div>
            <div className="h-2 w-full overflow-hidden rounded-full bg-[#E8DAC0]">
              <div
                className="h-full rounded-full transition-all"
                style={{ width: `${budgetPct}%`, backgroundColor: budgetColor }}
              />
            </div>
            {lintReport && (
              <div className="mt-2.5 grid grid-cols-2 gap-x-2 gap-y-1 font-mono text-[12px] text-[#756147]">
                <span>人设 {lintReport.tokenBudget.description}</span>
                <span>场景 {lintReport.tokenBudget.scenario}</span>
                <span>蓝灯 {lintReport.tokenBudget.constantLorebook}</span>
                <span>绿灯 {lintReport.tokenBudget.selectiveLorebook}</span>
                <span>开场 {lintReport.tokenBudget.firstMes}</span>
                <span>总计 {lintReport.tokenBudget.totalWithSelective}</span>
              </div>
            )}
          </div>
        </aside>

        {/* Center Column: Active Section Canvas */}
        <main ref={mainScrollRef} className="min-h-0 overflow-y-auto p-5 space-y-5">
          {isHydrating && (
            <div className="flex items-center gap-2 rounded-[8px] border border-[#D8C194] bg-[#FBF4E4] px-3.5 py-2 text-[12.5px] text-[#7D5B2B]">
              <span className="inline-block h-2 w-2 animate-pulse rounded-full bg-[#8E3535]" />
              <span>
                正在按需加载角色卡完整内容（人设、开场白、内嵌世界书与正则），加载完成后即可编辑、试玩或导出……
              </span>
            </div>
          )}
          <fieldset
            disabled={isHydrating}
            className={`min-w-0 border-0 p-0 m-0 space-y-5 ${
              isHydrating ? "opacity-65 pointer-events-none" : ""
            }`}
          >
          {section === "basic" && (
            <div className="space-y-4">
              <div className="grid grid-cols-1 gap-3.5 md:grid-cols-[1fr_120px_1fr]">
                <div>
                  <label className="mb-1.5 block text-[12.5px] font-medium text-[#5E4B35]">
                    角色 / 世界名称
                  </label>
                  <input
                    className={inputCls}
                    value={draft.name}
                    onChange={(e) => mutateDraft((p) => ({ ...p, name: e.target.value }))}
                    placeholder="如：雾港守灯人·莉莎"
                  />
                </div>
                <div>
                  <label className="mb-1.5 block text-[12.5px] font-medium text-[#5E4B35]">
                    版本号
                  </label>
                  <input
                    className={`${inputCls} font-mono`}
                    value={draft.characterVersion ?? ""}
                    onChange={(e) =>
                      mutateDraft((p) => ({ ...p, characterVersion: e.target.value }))
                    }
                    placeholder="1.0.0"
                  />
                </div>
                <div>
                  <label className="mb-1.5 block text-[12.5px] font-medium text-[#5E4B35]">
                    标签（逗号分隔）
                  </label>
                  <input
                    className={inputCls}
                    value={(draft.tags ?? []).join(", ")}
                    onChange={(e) =>
                      mutateDraft((p) => ({
                        ...p,
                        tags: e.target.value
                          .split(/[,，]+/)
                          .map((s) => s.trim())
                          .filter(Boolean),
                      }))
                    }
                    placeholder="悬疑, 日常, 奇幻"
                  />
                </div>
              </div>

              <div>
                <div className="mb-1.5 flex items-center justify-between gap-2">
                  <label className="text-[12.5px] font-medium text-[#4A3828]">
                    核心人设（Description）
                  </label>
                  <div className="flex items-center gap-2 text-[12px]">
                    <button
                      type="button"
                      disabled={copilotBusy}
                      onClick={() =>
                        void handleSendCopilot(
                          "请基于当前内容扩写并具象化核心人设（外貌细节、性格底线、说话习惯、隐藏软肋），通过 set_field 提案返回。",
                        )
                      }
                      className="rounded border border-[#C5A265]/60 bg-[#FBF6EA] px-2.5 py-1 text-[#6D5231] hover:border-[#8E3535] hover:text-[#7D2828] cursor-pointer"
                    >
                      ✦ AI 扩写
                    </button>
                    <button
                      type="button"
                      disabled={copilotBusy}
                      onClick={() =>
                        void handleSendCopilot(
                          "请将当前核心人设中偏重的世界观/地点/次要人物拆成 3~5 条绿灯世界书条目（配精准关键词），同时精简主设定常驻 Token。",
                        )
                      }
                      className="rounded border border-[#C5A265]/60 bg-[#FBF6EA] px-2.5 py-1 text-[#6D5231] hover:border-[#8E3535] hover:text-[#7D2828] cursor-pointer"
                    >
                      ✦ 拆进世界书
                    </button>
                  </div>
                </div>
                <textarea
                  rows={8}
                  className={textareaCls}
                  value={draft.description}
                  onChange={(e) => mutateDraft((p) => ({ ...p, description: e.target.value }))}
                  placeholder="填写核心人物档案、外貌与衣装特征、身份背景、行动逻辑与语言习惯（支持 {{char}} / {{user}} 宏）…"
                />
              </div>

              <div className="grid grid-cols-1 gap-3.5 md:grid-cols-2">
                <div>
                  <label className="mb-1.5 block text-[12.5px] font-medium text-[#5E4B35]">
                    性格摘要（Personality）
                  </label>
                  <textarea
                    rows={4}
                    className={textareaCls}
                    value={draft.personality}
                    onChange={(e) => mutateDraft((p) => ({ ...p, personality: e.target.value }))}
                    placeholder="提炼核心性格关键词与情绪触发点…"
                  />
                </div>
                <div>
                  <label className="mb-1.5 block text-[12.5px] font-medium text-[#5E4B35]">
                    初始场景与关系背景（Scenario）
                  </label>
                  <textarea
                    rows={4}
                    className={textareaCls}
                    value={draft.scenario}
                    onChange={(e) => mutateDraft((p) => ({ ...p, scenario: e.target.value }))}
                    placeholder="交代当前时间地点、{{char}} 与 {{user}} 的初始关系和眼前局势…"
                  />
                </div>
              </div>

              <details className="rounded-[9px] border border-[#DECBA8] bg-[#FBF6EB]/75 p-3.5">
                <summary className="cursor-pointer text-[13px] font-medium text-[#5A4632]">
                  进阶字段（对话范例 / 系统覆盖 / Post-History / 作者说明）
                </summary>
                <div className="mt-3.5 space-y-3.5">
                  <div>
                    <label className="mb-1.5 block text-[12px] font-medium text-[#6D5A42]">
                      对话文风范例（mes_example）
                    </label>
                    <textarea
                      rows={4}
                      className={textareaCls}
                      value={draft.mesExample ?? ""}
                      onChange={(e) => mutateDraft((p) => ({ ...p, mesExample: e.target.value }))}
                      placeholder="<START>\n{{user}}: …\n{{char}}: …"
                    />
                  </div>
                  <div className="grid grid-cols-1 gap-3.5 md:grid-cols-2">
                    <div>
                      <label className="mb-1.5 block text-[12px] font-medium text-[#6D5A42]">
                        卡内系统指令（system_prompt）
                      </label>
                      <textarea
                        rows={3}
                        className={textareaCls}
                        value={draft.systemPrompt ?? ""}
                        onChange={(e) =>
                          mutateDraft((p) => ({ ...p, systemPrompt: e.target.value }))
                        }
                      />
                    </div>
                    <div>
                      <label className="mb-1.5 block text-[12px] font-medium text-[#6D5A42]">
                        历史后置提示（post_history_instructions）
                      </label>
                      <textarea
                        rows={3}
                        className={textareaCls}
                        value={draft.postHistoryInstructions ?? ""}
                        onChange={(e) =>
                          mutateDraft((p) => ({
                            ...p,
                            postHistoryInstructions: e.target.value,
                          }))
                        }
                      />
                    </div>
                  </div>
                  <div>
                    <label className="mb-1.5 block text-[12px] font-medium text-[#6D5A42]">
                      作者说明（creator_notes，不发给模型）
                    </label>
                    <textarea
                      rows={2}
                      className={textareaCls}
                      value={draft.creatorNotes ?? ""}
                      onChange={(e) =>
                        mutateDraft((p) => ({ ...p, creatorNotes: e.target.value }))
                      }
                    />
                  </div>
                </div>
              </details>
            </div>
          )}

          {section === "greetings" && (
            <div className="space-y-4">
              <div className="flex items-center justify-between gap-2">
                <div className="text-[13.5px] font-semibold text-[#3B2C1D]">
                  开场白剧本（支持多分支开局切换）
                </div>
                <div className="flex items-center gap-2">
                  <GrimoireButton
                    variant="parchment"
                    size="xs"
                    disabled={copilotBusy}
                    onClick={() =>
                      void handleSendCopilot(
                        "请结合角色人设与场景，构思 1 条极具画面感、留有互动钩子的全新备用开场白（不要代替玩家发言），通过 add_greeting 提案返回。",
                      )
                    }
                  >
                    ✦ AI 写新开局
                  </GrimoireButton>
                  <GrimoireButton
                    variant="seal"
                    size="xs"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      mutateDraft((p) => ({
                        ...p,
                        alternateGreetings: [...(p.alternateGreetings ?? []), ""],
                      }));
                    }}
                  >
                    + 新增备用开场白
                  </GrimoireButton>
                </div>
              </div>

              <div className="rounded-[9px] border border-[#D8C5A0] bg-[#FBF6EB]/80 p-3.5">
                <div className="mb-2 flex items-center justify-between text-[12.5px]">
                  <span className="font-semibold text-[#7A2A34]">主开场白 #1（First Message）</span>
                  <button
                    type="button"
                    disabled={copilotBusy}
                    onClick={() =>
                      void handleSendCopilot(
                        "请润色主开场白 #1，去掉套话与空洞形容，增强感官细节与开局悬念，通过 set_field(firstMes) 提案返回。",
                      )
                    }
                    className="rounded border border-[#C5A265]/60 px-2.5 py-1 text-[12px] text-[#6D5231] hover:border-[#8E3535] cursor-pointer"
                  >
                    ✦ AI 去套话润色
                  </button>
                </div>
                <textarea
                  rows={8}
                  className={textareaCls}
                  value={draft.firstMes}
                  onChange={(e) => mutateDraft((p) => ({ ...p, firstMes: e.target.value }))}
                  placeholder="写下玩家翻开第一页看到的场景、动作与第一句台词…"
                />
              </div>

              {(draft.alternateGreetings ?? []).map((alt, idx) => (
                <div
                  key={`alt-greeting-${idx}`}
                  className="rounded-[9px] border border-[#DECBA8] bg-[#FFFDF8] p-3.5"
                >
                  <div className="mb-2 flex items-center justify-between text-[12.5px]">
                    <span className="font-medium text-[#4A3828]">备用开场白 #{idx + 2}</span>
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        mutateDraft((p) => ({
                          ...p,
                          alternateGreetings: (p.alternateGreetings ?? []).filter(
                            (_, i) => i !== idx,
                          ),
                        }));
                      }}
                      className="text-[12px] text-[#963434] hover:underline cursor-pointer"
                    >
                      删除
                    </button>
                  </div>
                  <textarea
                    rows={6}
                    className={textareaCls}
                    value={alt}
                    onChange={(e) => {
                      const val = e.target.value;
                      mutateDraft((p) => ({
                        ...p,
                        alternateGreetings: (p.alternateGreetings ?? []).map((item, i) =>
                          i === idx ? val : item,
                        ),
                      }));
                    }}
                    placeholder="填写另一条时间线、身份或氛围的开场白…"
                  />
                </div>
              ))}
            </div>
          )}

          {section === "worldbook" && (
            <div className="grid min-h-[460px] grid-cols-1 gap-3.5 md:grid-cols-[232px_minmax(0,1fr)]">
              <div className="flex flex-col rounded-[9px] border border-[#DECBA8] bg-[#FBF6EB]/85 p-2.5">
                <div className="mb-2.5 flex items-center gap-1.5">
                  <GrimoireButton
                    variant="seal"
                    size="xs"
                    className="flex-1"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      const entry = createBlankLoreEntry(draft.lorebook.length);
                      mutateDraft((p) => ({ ...p, lorebook: [...p.lorebook, entry] }));
                      setSelectedLoreId(entry.id);
                    }}
                  >
                    + 新词条
                  </GrimoireButton>
                  <GrimoireButton
                    variant="parchment"
                    size="xs"
                    disabled={copilotBusy}
                    onClick={() =>
                      void handleSendCopilot(
                        "请根据当前角色设定和参考素材，补充 3 条最关键的世界书词条（包含 1 条核心规则蓝灯和 2 条地点/人物绿灯），使用 upsert_lorebook 提案。",
                      )
                    }
                  >
                    ✦ AI 补齐
                  </GrimoireButton>
                </div>
                <div className="flex-1 space-y-1.5 overflow-y-auto">
                  {draft.lorebook.length === 0 ? (
                    <div className="p-3 text-center text-[12px] text-[#8A7557]">
                      暂无内嵌世界书条目
                    </div>
                  ) : (
                    draft.lorebook.map((entry) => {
                      const active = selectedLore?.id === entry.id;
                      return (
                        <button
                          key={entry.id}
                          type="button"
                          onClick={() => setSelectedLoreId(entry.id)}
                          className={`w-full rounded-[7px] border px-2.5 py-2 text-left text-[12.5px] cursor-pointer ${
                            active
                              ? "border-[#9E3B49]/60 bg-[#F4E3D7]/80 font-medium text-[#7A2A34]"
                              : "border-transparent hover:bg-[#F3E9D4]"
                          }`}
                        >
                          <div className="flex items-center gap-2">
                            <span
                              className={`h-2 w-2 shrink-0 rounded-full ${
                                !entry.enabled
                                  ? "bg-[#B8A890]"
                                  : entry.constant
                                    ? "bg-[#3858A8]"
                                    : "bg-[#2E7D4F]"
                              }`}
                              title={
                                !entry.enabled
                                  ? "已停用"
                                  : entry.constant
                                    ? "蓝灯常驻"
                                    : "绿灯触发"
                              }
                            />
                            <span className="truncate">{entry.name || "未命名词条"}</span>
                          </div>
                          {!entry.constant && entry.keys.length > 0 && (
                            <div className="mt-1 truncate pl-4 text-[12px] text-[#836E55]">
                              {entry.keys.join(" · ")}
                            </div>
                          )}
                        </button>
                      );
                    })
                  )}
                </div>
              </div>

              {selectedLore ? (
                <div className="rounded-[9px] border border-[#DECBA8] bg-[#FFFDF8] p-4 space-y-3.5">
                  <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#E7D8BC] pb-2.5">
                    <input
                      className={`${inputCls} max-w-[280px] font-medium`}
                      value={selectedLore.name}
                      onChange={(e) => {
                        const val = e.target.value;
                        mutateDraft((p) => ({
                          ...p,
                          lorebook: p.lorebook.map((item) =>
                            item.id === selectedLore.id ? { ...item, name: val } : item,
                          ),
                        }));
                      }}
                    />
                    <div className="flex items-center gap-3 text-[12.5px]">
                      <label className="inline-flex items-center gap-1.5 cursor-pointer">
                        <GrimoireCheckbox
                          checked={Boolean(selectedLore.enabled)}
                          disabled={isHydrating}
                          ariaLabel="启用世界书词条"
                          onChange={(checked) => {
                            mutateDraft((p) => ({
                              ...p,
                              lorebook: p.lorebook.map((item) =>
                                item.id === selectedLore.id ? { ...item, enabled: checked } : item,
                              ),
                            }));
                          }}
                        />
                        <span>启用</span>
                      </label>
                      <label className="inline-flex items-center gap-1.5 cursor-pointer text-[#3858A8]">
                        <GrimoireCheckbox
                          checked={Boolean(selectedLore.constant)}
                          disabled={isHydrating}
                          ariaLabel="蓝灯常驻"
                          onChange={(checked) => {
                            mutateDraft((p) => ({
                              ...p,
                              lorebook: p.lorebook.map((item) =>
                                item.id === selectedLore.id
                                  ? { ...item, constant: checked }
                                  : item,
                              ),
                            }));
                          }}
                        />
                        <span>蓝灯常驻</span>
                      </label>
                      <button
                        type="button"
                        onClick={() => {
                          mutateDraft((p) => ({
                            ...p,
                            lorebook: p.lorebook.filter((item) => item.id !== selectedLore.id),
                          }));
                        }}
                        className="text-[#963434] hover:underline cursor-pointer"
                      >
                        删除
                      </button>
                    </div>
                  </div>

                  <div className="grid grid-cols-1 gap-3 md:grid-cols-[1fr_164px]">
                    <div>
                      <label className="mb-1.5 block text-[12px] font-medium text-[#6D5A42]">
                        触发关键词（逗号分隔，蓝灯可留空）
                      </label>
                      <input
                        className={inputCls}
                        value={selectedLore.keys.join(", ")}
                        onChange={(e) => {
                          const keys = e.target.value
                            .split(/[,，、]+/)
                            .map((s) => s.trim())
                            .filter(Boolean);
                          mutateDraft((p) => ({
                            ...p,
                            lorebook: p.lorebook.map((item) =>
                              item.id === selectedLore.id ? { ...item, keys } : item,
                            ),
                          }));
                        }}
                        placeholder="如：雾港, 主灯塔, 守灯人"
                      />
                    </div>
                    <div>
                      <label className="mb-1.5 block text-[12px] font-medium text-[#6D5A42]">
                        注入位置
                      </label>
                      <Select
                        tone="auto"
                        size="sm"
                        disabled={isHydrating}
                        aria-label="注入位置"
                        value={selectedLore.position ?? "after_char"}
                        onChange={(val) => {
                          const pos = val as TheaterLorebookPosition;
                          mutateDraft((p) => ({
                            ...p,
                            lorebook: p.lorebook.map((item) =>
                              item.id === selectedLore.id ? { ...item, position: pos } : item,
                            ),
                          }));
                        }}
                        options={THEATER_LOREBOOK_POSITION_OPTIONS}
                      />
                    </div>
                  </div>

                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                    <div>
                      <label className="mb-1.5 block text-[12px] font-medium text-[#6D5A42]">
                        深度 @D
                      </label>
                      <input
                        type="number"
                        min={0}
                        max={20}
                        disabled={(selectedLore.position ?? "after_char") !== "at_depth"}
                        className={`${inputCls} font-mono disabled:opacity-50`}
                        value={selectedLore.depth ?? 4}
                        onChange={(e) => {
                          const depth = Math.max(0, Number(e.target.value) || 0);
                          mutateDraft((p) => ({
                            ...p,
                            lorebook: p.lorebook.map((item) =>
                              item.id === selectedLore.id ? { ...item, depth } : item,
                            ),
                          }));
                        }}
                      />
                    </div>
                    <div>
                      <label className="mb-1.5 block text-[12px] font-medium text-[#6D5A42]">
                        顺序 Order
                      </label>
                      <input
                        type="number"
                        className={`${inputCls} font-mono`}
                        value={selectedLore.order ?? 100}
                        onChange={(e) => {
                          const order = Number(e.target.value) || 100;
                          mutateDraft((p) => ({
                            ...p,
                            lorebook: p.lorebook.map((item) =>
                              item.id === selectedLore.id ? { ...item, order } : item,
                            ),
                          }));
                        }}
                      />
                    </div>
                    <div>
                      <label className="mb-1.5 block text-[12px] font-medium text-[#6D5A42]">
                        递归延迟
                      </label>
                      <input
                        type="number"
                        min={0}
                        max={10}
                        aria-label="递归延迟层级"
                        placeholder="0 (不延迟)"
                        className={`${inputCls} font-mono`}
                        value={selectedLore.delayUntilRecursion ?? ""}
                        onChange={(e) => {
                          const raw = e.target.value.trim();
                          const nextVal = !raw
                            ? null
                            : (() => {
                                const n = Math.min(10, Math.max(0, Math.floor(Number(raw) || 0)));
                                return n > 0 ? n : null;
                              })();
                          mutateDraft((p) => ({
                            ...p,
                            lorebook: p.lorebook.map((item) =>
                              item.id === selectedLore.id
                                ? { ...item, delayUntilRecursion: nextVal }
                                : item,
                            ),
                          }));
                        }}
                      />
                    </div>
                  </div>

                  {(selectedLore.position ?? "after_char") === "outlet" && (
                    <div>
                      <label className="mb-1.5 block text-[12px] font-medium text-[#6D5A42]">
                        Outlet 名称（供模板 {"{{outlet::名称}}"} 占位引用）
                      </label>
                      <input
                        aria-label="Outlet 出口名称"
                        className={inputCls}
                        placeholder="如：status_slot"
                        value={selectedLore.outletName ?? ""}
                        onChange={(e) => {
                          const val = e.target.value;
                          mutateDraft((p) => ({
                            ...p,
                            lorebook: p.lorebook.map((item) =>
                              item.id === selectedLore.id
                                ? { ...item, outletName: val.trim() ? val : undefined }
                                : item,
                            ),
                          }));
                        }}
                      />
                    </div>
                  )}

                  <div>
                    <label className="mb-1.5 block text-[12px] font-medium text-[#6D5A42]">
                      条目正文
                    </label>
                    <textarea
                      rows={10}
                      className={textareaCls}
                      value={selectedLore.content}
                      onChange={(e) => {
                        const content = e.target.value;
                        mutateDraft((p) => ({
                          ...p,
                          lorebook: p.lorebook.map((item) =>
                            item.id === selectedLore.id ? { ...item, content } : item,
                          ),
                        }));
                      }}
                      placeholder="写清楚该地点、组织、道具或规则的具体细节、例外条款和角色知情边界…"
                    />
                  </div>
                </div>
              ) : (
                <div className="flex items-center justify-center rounded-[9px] border border-dashed border-[#D8C5A0] p-6 text-[12.5px] text-[#836E55]">
                  点击左侧「+ 新词条」或「✦ AI 补齐」创建内嵌世界书。
                </div>
              )}
            </div>
          )}

          {section === "regex" && (
            <div className="space-y-3.5">
              {/* Quick Light-Frontend Template Strip */}
              <div className="flex flex-wrap items-center justify-between gap-2.5 rounded-[9px] border border-[#DECBA8] bg-[#FBF6EB]/85 px-3.5 py-2.5">
                <div className="text-[12.5px] text-[#5A4632]">
                  一键套用零 iframe 轻前端模板（自动适配羊皮纸 / 素白 / 暮夜墨）：
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  {LIGHT_FRONTEND_TEMPLATES.map((tpl) => (
                    <button
                      key={tpl.id}
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("brass");
                        const nextScript: TheaterRegexScript = {
                          ...tpl.script,
                          id: `${tpl.id}_${Date.now().toString(36)}`,
                        };
                        mutateDraft((p) => ({
                          ...p,
                          regexScripts: [...(p.regexScripts ?? []), nextScript],
                        }));
                        setSelectedRegexId(nextScript.id);
                        setRegexPreviewSample(tpl.sample);
                        flashNotice(`已添加轻前端模板「${tpl.label}」`);
                      }}
                      className="rounded-full border border-[#C5A265]/65 bg-[#FFFDF8] px-3 py-1 text-[12px] text-[#5B4226] hover:border-[#8E3535] hover:text-[#7D2828] cursor-pointer"
                    >
                      + {tpl.label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="grid grid-cols-1 gap-3.5 md:grid-cols-[210px_minmax(0,1fr)]">
                <div className="rounded-[9px] border border-[#DECBA8] bg-[#FBF6EB]/80 p-2.5 space-y-1.5">
                  <GrimoireButton
                    variant="seal"
                    size="xs"
                    className="w-full mb-1.5"
                    onClick={() => {
                      const nextScript: TheaterRegexScript = {
                        id: `rx_${Date.now().toString(36)}`,
                        name: "新正则脚本",
                        enabled: true,
                        findRegex: "/<note>([\\s\\S]*?)<\\/note>/g",
                        replaceString: "<div>$1</div>",
                        placement: ["ai_output"],
                        markdownOnly: true,
                        promptOnly: false,
                        runOnEdit: false,
                      };
                      mutateDraft((p) => ({
                        ...p,
                        regexScripts: [...(p.regexScripts ?? []), nextScript],
                      }));
                      setSelectedRegexId(nextScript.id);
                    }}
                  >
                    + 空白正则
                  </GrimoireButton>
                  {(draft.regexScripts ?? []).map((rx) => (
                    <button
                      key={rx.id}
                      type="button"
                      onClick={() => setSelectedRegexId(rx.id)}
                      className={`flex w-full items-center gap-2 rounded-[7px] border px-2.5 py-2 text-left text-[12.5px] cursor-pointer ${
                        selectedRegex?.id === rx.id
                          ? "border-[#9E3B49]/60 bg-[#F4E3D7]/80 font-medium text-[#7A2A34]"
                          : "border-transparent hover:bg-[#F3E9D4]"
                      } ${rx.enabled === false ? "opacity-60" : ""}`}
                    >
                      <span
                        aria-hidden="true"
                        className={`h-2 w-2 shrink-0 rounded-full ${
                          rx.enabled === false ? "bg-[#B5A68E]" : "bg-[#2F7A52]"
                        }`}
                        title={rx.enabled === false ? "已停用" : "已启用"}
                      />
                      <span className="truncate">{rx.name || "未命名正则"}</span>
                    </button>
                  ))}
                </div>

                {selectedRegex ? (
                  <div className="space-y-3.5 rounded-[9px] border border-[#DECBA8] bg-[#FFFDF8] p-4">
                    <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#E7D8BC] pb-2.5">
                      <input
                        className={`${inputCls} max-w-[260px] font-medium`}
                        value={selectedRegex.name}
                        onChange={(e) => {
                          const val = e.target.value;
                          mutateDraft((p) => ({
                            ...p,
                            regexScripts: (p.regexScripts ?? []).map((r) =>
                              r.id === selectedRegex.id ? { ...r, name: val } : r,
                            ),
                          }));
                        }}
                      />
                      <div className="flex flex-wrap items-center gap-3 text-[12.5px]">
                        <label className="inline-flex items-center gap-1.5 cursor-pointer">
                          <GrimoireCheckbox
                            checked={selectedRegex.enabled !== false}
                            disabled={isHydrating}
                            ariaLabel="启用正则脚本"
                            onChange={(checked) => {
                              mutateDraft((p) => ({
                                ...p,
                                regexScripts: (p.regexScripts ?? []).map((r) =>
                                  r.id === selectedRegex.id ? { ...r, enabled: checked } : r,
                                ),
                              }));
                            }}
                          />
                          <span>启用</span>
                        </label>
                        <label className="inline-flex items-center gap-1.5 cursor-pointer">
                          <GrimoireCheckbox
                            checked={Boolean(selectedRegex.markdownOnly)}
                            disabled={isHydrating}
                            ariaLabel="仅展示态"
                            onChange={(checked) => {
                              mutateDraft((p) => ({
                                ...p,
                                regexScripts: (p.regexScripts ?? []).map((r) =>
                                  r.id === selectedRegex.id ? { ...r, markdownOnly: checked } : r,
                                ),
                              }));
                            }}
                          />
                          <span>仅展示态</span>
                        </label>
                        <label className="inline-flex items-center gap-1.5 cursor-pointer">
                          <GrimoireCheckbox
                            checked={Boolean(selectedRegex.promptOnly)}
                            disabled={isHydrating}
                            ariaLabel="仅提示词"
                            onChange={(checked) => {
                              mutateDraft((p) => ({
                                ...p,
                                regexScripts: (p.regexScripts ?? []).map((r) =>
                                  r.id === selectedRegex.id ? { ...r, promptOnly: checked } : r,
                                ),
                              }));
                            }}
                          />
                          <span>仅提示词</span>
                        </label>
                        <button
                          type="button"
                          onClick={() =>
                            mutateDraft((p) => ({
                              ...p,
                              regexScripts: (p.regexScripts ?? []).filter(
                                (r) => r.id !== selectedRegex.id,
                              ),
                            }))
                          }
                          className="text-[#963434] hover:underline cursor-pointer"
                        >
                          删除
                        </button>
                      </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-x-3.5 gap-y-2 text-[12px] text-[#5A4632]">
                      <span className="font-medium text-[#6D5A42]">作用时机：</span>
                      {WORKSHOP_REGEX_PLACEMENT_OPTIONS.map((opt) => {
                        const active = (selectedRegex.placement ?? []).includes(opt.value);
                        return (
                          <label
                            key={opt.value}
                            className="inline-flex items-center gap-1.5 cursor-pointer"
                          >
                            <GrimoireCheckbox
                              checked={active}
                              disabled={isHydrating}
                              ariaLabel={`作用时机：${opt.label}`}
                              onChange={(checked) => {
                                mutateDraft((p) => ({
                                  ...p,
                                  regexScripts: (p.regexScripts ?? []).map((r) => {
                                    if (r.id !== selectedRegex.id) return r;
                                    const current = r.placement ?? [];
                                    const nextPlacement = checked
                                      ? current.includes(opt.value)
                                        ? current
                                        : [...current, opt.value]
                                      : current.filter((item) => item !== opt.value);
                                    return { ...r, placement: nextPlacement };
                                  }),
                                }));
                              }}
                            />
                            <span>{opt.label}</span>
                          </label>
                        );
                      })}
                    </div>

                    <div>
                      <label className="mb-1.5 block text-[12px] font-medium text-[#6D5A42]">
                        匹配正则（findRegex）
                      </label>
                      <input
                        className={`${inputCls} font-mono text-[12.5px]`}
                        value={selectedRegex.findRegex}
                        onChange={(e) => {
                          const val = e.target.value;
                          mutateDraft((p) => ({
                            ...p,
                            regexScripts: (p.regexScripts ?? []).map((r) =>
                              r.id === selectedRegex.id ? { ...r, findRegex: val } : r,
                            ),
                          }));
                        }}
                      />
                    </div>
                    <div>
                      <label className="mb-1.5 block text-[12px] font-medium text-[#6D5A42]">
                        替换 HTML / CSS（replaceString）
                      </label>
                      <textarea
                        rows={5}
                        className={`${textareaCls} font-mono text-[12.5px]`}
                        value={selectedRegex.replaceString}
                        onChange={(e) => {
                          const val = e.target.value;
                          mutateDraft((p) => ({
                            ...p,
                            regexScripts: (p.regexScripts ?? []).map((r) =>
                              r.id === selectedRegex.id ? { ...r, replaceString: val } : r,
                            ),
                          }));
                        }}
                      />
                    </div>

                    {/* Live Zero-Iframe Shadow DOM Preview */}
                    <div className="rounded-[8px] border border-[#D8C5A0] bg-[#F7EEDD]/65 p-3 space-y-2.5">
                      <div className="flex flex-wrap items-center justify-between gap-2 text-[12.5px]">
                        <span className="font-medium text-[#5A4632]">
                          实时 Shadow DOM 轻前端预览
                        </span>
                        <div className="inline-flex items-center gap-1.5">
                          {(
                            [
                              ["parchment", "羊皮纸"],
                              ["vellum", "素白"],
                              ["nocturne", "暮夜墨"],
                            ] as const
                          ).map(([tId, lbl]) => (
                            <button
                              key={tId}
                              type="button"
                              onClick={() => setPreviewStageTheme(tId)}
                              className={`rounded px-2 py-0.5 text-[12px] cursor-pointer ${
                                previewStageTheme === tId
                                  ? "bg-[#3B2E24] text-[#FBF5E8]"
                                  : "text-[#6D5B47]"
                              }`}
                            >
                              {lbl}
                            </button>
                          ))}
                        </div>
                      </div>
                      <input
                        className={`${inputCls} font-mono text-[12px]`}
                        value={regexPreviewSample}
                        onChange={(e) => setRegexPreviewSample(e.target.value)}
                        placeholder="输入测试样例文本（如 <sms>你好</sms>）…"
                      />
                      <div
                        className="rounded-[8px] border border-[#D4C09B] p-3"
                        style={{
                          backgroundColor:
                            previewStageTheme === "nocturne"
                              ? "#1E1B1A"
                              : previewStageTheme === "vellum"
                                ? "#FFFFFF"
                                : "#FAF4E7",
                        }}
                      >
                        <TheaterLightShadowWidget
                          html={renderRegexSamplePreview(selectedRegex, regexPreviewSample)}
                          title={selectedRegex.name}
                          stageTheme={previewStageTheme}
                        />
                      </div>
                    </div>
                  </div>
                ) : (
                  <div className="flex items-center justify-center rounded-[9px] border border-dashed border-[#D8C5A0] p-6 text-[12.5px] text-[#836E55]">
                    选择上方轻前端模板或新建正则脚本即可实时预览效果。
                  </div>
                )}
              </div>
            </div>
          )}

          {section === "cover" && (
            <div className="grid grid-cols-1 gap-4 md:grid-cols-[248px_minmax(0,1fr)]">
              <div className="flex flex-col items-center gap-3 rounded-[10px] border border-[#D8C5A0] bg-[#FBF6EB] p-3.5">
                <div className="aspect-[3/4] w-full overflow-hidden rounded-[8px] border border-[#C5A265]/60 bg-[#EFE4CE] flex items-center justify-center">
                  {coverPreviewUrl ? (
                    <img
                      src={coverPreviewUrl}
                      alt={draft.name}
                      className="h-full w-full object-cover"
                    />
                  ) : (
                    <span className="px-4 text-center text-[12px] leading-relaxed text-[#836E55]">
                      暂未设置立绘封面（导出 PNG 将自动使用羊皮纸纹章封面）
                    </span>
                  )}
                </div>
                <GrimoireButton
                  variant="parchment"
                  size="sm"
                  className="w-full"
                  onClick={() => coverFileRef.current?.click()}
                >
                  上传本地封面图 (PNG/JPG)
                </GrimoireButton>
              </div>

              <div className="space-y-3.5 rounded-[10px] border border-[#DECBA8] bg-[#FFFDF8] p-4">
                <div className="text-[13.5px] font-semibold text-[#3B2C1D]">
                  ✦ AI 封面立绘工坊（直连 Elaina 生图配置）
                </div>
                <p className="text-[12.5px] leading-relaxed text-[#7A664C]">
                  自动生成 1024×1536 竖版角色封面并直接绑定到当前角色卡，导出 PNG 时自动封入卡图。
                </p>
                <textarea
                  rows={5}
                  className={textareaCls}
                  value={coverPromptDraft}
                  onChange={(e) => setCoverPromptDraft(e.target.value)}
                  placeholder="输入英文或中文画面提示词（留空则自动根据当前角色名与人设生成）…"
                />
                <div className="flex flex-wrap items-center gap-2">
                  <GrimoireButton
                    variant="seal"
                    size="sm"
                    disabled={generatingCover}
                    onClick={() => void handleGenerateCover()}
                  >
                    {generatingCover ? "正在绘制封面立绘…" : "✦ AI 生成封面立绘"}
                  </GrimoireButton>
                  <GrimoireButton
                    variant="parchment"
                    size="sm"
                    onClick={() =>
                      setCoverPromptDraft(
                        `anime visual novel portrait illustration, ${draft.name}, ${draft.description.slice(0, 220)}, atmospheric warm lighting, detailed eyes and outfit, vertical composition`,
                      )
                    }
                  >
                    从人设提取提示词
                  </GrimoireButton>
                </div>
              </div>
            </div>
          )}

          {section === "export" && (
            <div className="space-y-4">
              {/* Export Action Strip */}
              <div className="rounded-[10px] border border-[#D8C5A0] bg-[#FBF6EB] p-4 space-y-3">
                <div className="text-[13.5px] font-semibold text-[#3B2C1D]">
                  标准酒馆角色卡导出（同时兼容 V2 / V3 规范）
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  <GrimoireButton
                    variant="seal"
                    size="sm"
                    disabled={exporting || isHydrating}
                    onClick={() => void handleExport("png")}
                  >
                    导出标准 PNG 卡图（含 chara + ccv3）
                  </GrimoireButton>
                  <GrimoireButton
                    variant="parchment"
                    size="sm"
                    disabled={exporting || isHydrating}
                    onClick={() => void handleExport("json_v3")}
                  >
                    导出 V3 JSON
                  </GrimoireButton>
                  <GrimoireButton
                    variant="parchment"
                    size="sm"
                    disabled={exporting || isHydrating}
                    onClick={() => void handleExport("json_v2")}
                  >
                    导出 V2 JSON
                  </GrimoireButton>
                </div>
              </div>

              {/* External Agent Source Directory Interop */}
              <div className="rounded-[10px] border border-[#DECBA8] bg-[#FFFDF8] p-4 space-y-2.5">
                <div className="text-[13.5px] font-semibold text-[#3B2C1D]">
                  外部 Agent 源码目录互通（兼容 TavernWeave / Antigravity / Git）
                </div>
                <p className="text-[12px] leading-relaxed text-[#7A664C]">
                  可将本卡拆解为可读的 Markdown + JSON 目录供外部 Agent 协同改写，改完后一键热重载回工坊。
                </p>
                <div className="flex flex-wrap items-center gap-2">
                  <input
                    className={`${inputCls} flex-1 min-w-[240px] font-mono text-[12.5px]`}
                    value={workspaceDir}
                    onChange={(e) => setWorkspaceDir(e.target.value)}
                    placeholder="填写本地源码目录路径（如 E:/Cards/my_world_src）"
                  />
                  <GrimoireButton
                    variant="parchment"
                    size="sm"
                    disabled={syncingWorkspace || isHydrating}
                    onClick={() => void handleExportWorkspace()}
                  >
                    导出至目录
                  </GrimoireButton>
                  <GrimoireButton
                    variant="seal"
                    size="sm"
                    disabled={syncingWorkspace}
                    onClick={() => void handleImportWorkspace()}
                  >
                    从目录热重载
                  </GrimoireButton>
                </div>
              </div>

              {/* Static Lint Report */}
              <div className="rounded-[10px] border border-[#DECBA8] bg-[#FFFDF8] p-4 space-y-2.5">
                <div className="flex items-center justify-between">
                  <span className="text-[13.5px] font-semibold text-[#3B2C1D]">
                    静态体检报告（真实 BPE 预算 + 语法与兼容性）
                  </span>
                  {lintReport && (
                    <span className="text-[12px] text-[#756147]">
                      {lintReport.errorCount} 报错 · {lintReport.warnCount} 警告
                    </span>
                  )}
                </div>
                {!lintReport || lintReport.issues.length === 0 ? (
                  <div className="rounded-[8px] border border-[#B8D8C2] bg-[#F1F9F3] px-3.5 py-2.5 text-[12.5px] text-[#285E3E]">
                    ✦ 所有静态检查项均已通过，可直接导出或在剧场试玩。
                  </div>
                ) : (
                  <div className="space-y-2">
                    {lintReport.issues.map((issue, idx) => (
                      <div
                        key={`lint-${idx}`}
                        className={`flex items-start justify-between gap-2.5 rounded-[8px] border px-3.5 py-2.5 text-[12.5px] ${
                          issue.severity === "error"
                            ? "border-[#D9A3A3] bg-[#FDF2F2] text-[#7D2424]"
                            : issue.severity === "warn"
                              ? "border-[#E2C894] bg-[#FDF8EC] text-[#73511E]"
                              : "border-[#D8CBB3] bg-[#FAF6ED] text-[#5C4C3A]"
                        }`}
                      >
                        <div className="space-y-0.5">
                          <div className="font-medium">{issue.message}</div>
                          <div className="text-[12px] opacity-85">{issue.suggestion}</div>
                        </div>
                        <button
                          type="button"
                          onClick={() => setSection(issue.section)}
                          className="shrink-0 rounded border border-current/35 px-2.5 py-1 text-[12px] cursor-pointer"
                        >
                          定位
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}
          </fieldset>
        </main>

        {/* Right Column: Built-in AI Card Copilot with Reviewable Diff Proposals */}
        <aside className="flex min-h-0 flex-col border-l border-[#DFCEA9] bg-[#F7EEDD]/72">
          <div className="flex shrink-0 items-center justify-between border-b border-[#DECBA8] px-3.5 py-2.5">
            <div>
              <div className="text-[13.5px] font-semibold text-[#3B2C1D]">✦ AI 写卡副驾驶</div>
              <div className="text-[12px] text-[#836E55]">
                审阅提案后再写入，绝不私自覆盖手稿
              </div>
            </div>
            <button
              type="button"
              onClick={() =>
                setCopilotTurns((prev) => prev.slice(0, 1))
              }
              className="rounded border border-[#D4C09B] px-2 py-1 text-[12px] text-[#756147] hover:text-[#2F2418] cursor-pointer"
            >
              清空对话
            </button>
          </div>

          {materialFileName && (
            <div className="flex shrink-0 items-center justify-between gap-2 border-b border-[#DECBA8] bg-[#F4E6CE] px-3.5 py-2 text-[12px] text-[#6B4A23]">
              <span className="truncate">
                📎 已挂载素材：{materialFileName}（{materialText.length} 字）
              </span>
              <button
                type="button"
                onClick={() => {
                  setMaterialFileName(null);
                  setMaterialText("");
                }}
                className="shrink-0 text-[#8E3535] hover:underline cursor-pointer"
              >
                移除
              </button>
            </div>
          )}

          {/* Quick Starter Chips */}
          <div className="flex shrink-0 flex-wrap gap-1.5 border-b border-[#E5D6B8] px-3 py-2.5">
            {[
              "根据当前想法补全核心人设与场景",
              "写 2 条不同氛围的开场白",
              "拆分 4 条蓝/绿灯世界书条目",
              "审查人设漏洞与 OOC 风险",
            ].map((q) => (
              <button
                key={q}
                type="button"
                disabled={copilotBusy || isHydrating}
                onClick={() => void handleSendCopilot(q)}
                className="rounded-full border border-[#D4C09B] bg-[#FBF6EA] px-2.5 py-1 text-[12px] text-[#5B452E] hover:border-[#8E3535] hover:text-[#7D2828] disabled:opacity-45 cursor-pointer"
              >
                {q}
              </button>
            ))}
          </div>

          {/* Chat Feed + Reviewable Diff Proposal Cards */}
          <div
            ref={copilotScrollRef}
            className="flex-1 min-h-0 overflow-y-auto p-3 space-y-3 select-text"
          >
            {copilotTurns.map((turn) => (
              <div
                key={turn.id}
                className={`rounded-[9px] border p-3 text-[12.5px] leading-relaxed ${
                  turn.role === "user"
                    ? "ml-4 border-[#C8B289] bg-[#EFE3CC]/75 text-[#2F2418]"
                    : "border-[#DFCFAF] bg-[#FFFDF8] text-[#2F2418]"
                }`}
              >
                <div className="whitespace-pre-wrap break-words">{turn.content}</div>
                {turn.modelUsed && (
                  <div className="mt-1.5 font-mono text-[12px] text-[#8A7557]">
                    {turn.modelUsed}
                  </div>
                )}

                {turn.proposals && turn.proposals.length > 0 && (
                  <div className="mt-2.5 space-y-2 border-t border-[#E6D7BA] pt-2.5">
                    <div className="flex items-center justify-between text-[12px] font-medium text-[#7A2A34]">
                      <span>结构化修改提案（{turn.proposals.length} 项）</span>
                      {turn.proposals.length >= 2 && (
                        <button
                          type="button"
                          onClick={() => handleAdoptAllProposals(turn)}
                          className="rounded bg-[#9E3B49] px-2 py-0.5 text-[12px] text-[#FDF8EE] hover:bg-[#862D3A] cursor-pointer"
                        >
                          全部采纳
                        </button>
                      )}
                    </div>
                    {turn.proposals.map((prop) => {
                      const status = turn.appliedIds?.[prop.id];
                      const previewText =
                        prop.value ??
                        prop.lorebookEntry?.content ??
                        prop.regexScript?.replaceString ??
                        prop.tags?.join(", ") ??
                        "";
                      return (
                        <div
                          key={prop.id}
                          className={`rounded-[7px] border p-2.5 text-[12px] ${
                            status === "applied"
                              ? "border-[#A9CFAF] bg-[#F2F9F3]"
                              : status === "dismissed"
                                ? "border-[#E0D4BE] bg-[#F7F2E8] opacity-60"
                                : "border-[#D8C29B] bg-[#FAF4E7]"
                          }`}
                        >
                          <div className="flex items-start justify-between gap-2">
                            <div className="font-medium text-[#3B2C1D]">{prop.summary}</div>
                            <span className="shrink-0 rounded bg-[#E9DAC0] px-1.5 py-0.5 font-mono text-[12px] text-[#6B5233]">
                              {prop.op}
                            </span>
                          </div>
                          {previewText && (
                            <div className="mt-1.5 max-h-[90px] overflow-y-auto whitespace-pre-wrap rounded bg-white/75 p-2 text-[12px] text-[#524130]">
                              {previewText.slice(0, 360)}
                              {previewText.length > 360 ? "……" : ""}
                            </div>
                          )}
                          <div className="mt-2 flex items-center justify-end gap-2">
                            {status === "applied" ? (
                              <span className="text-[12px] font-medium text-[#286440]">
                                ✓ 已采纳写入
                              </span>
                            ) : status === "dismissed" ? (
                              <span className="text-[12px] text-[#8A7557]">已忽略</span>
                            ) : (
                              <>
                                <button
                                  type="button"
                                  onClick={() => handleDismissProposal(turn.id, prop.id)}
                                  className="rounded border border-[#D4C09B] px-2.5 py-1 text-[12px] text-[#756147] hover:text-[#2F2418] cursor-pointer"
                                >
                                  忽略
                                </button>
                                <button
                                  type="button"
                                  onClick={() => handleAdoptProposal(turn.id, prop)}
                                  className="rounded bg-[#9E3B49] px-2.5 py-1 text-[12px] font-medium text-[#FDF8EE] hover:bg-[#862D3A] cursor-pointer"
                                >
                                  采纳写入
                                </button>
                              </>
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            ))}
            {copilotBusy && (
              <div className="rounded-[9px] border border-[#DFCFAF] bg-[#FFFDF8] px-3.5 py-2.5 text-[12.5px] text-[#7A664C]">
                正在构思并生成结构化提案……
              </div>
            )}
          </div>

          {/* Copilot Input */}
          <div className="shrink-0 border-t border-[#DECBA8] bg-[#FBF6EA] p-3">
            <div className="flex gap-2">
              <textarea
                rows={2}
                disabled={isHydrating}
                value={copilotInput}
                onChange={(e) => setCopilotInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && !e.shiftKey) {
                    e.preventDefault();
                    void handleSendCopilot();
                  }
                }}
                placeholder={
                  isHydrating
                    ? "角色卡完整内容加载中，请稍候……"
                    : "告诉写卡副驾驶你想写什么或怎么改… (Enter 发送)"
                }
                className="min-w-0 flex-1 rounded-[7px] border border-[#D4C2A2] bg-white px-3 py-2 text-[12.5px] text-[#2F2418] focus:border-[#8E3535] focus:outline-none resize-none select-text disabled:opacity-60"
              />
              <GrimoireButton
                variant="seal"
                size="sm"
                disabled={copilotBusy || isHydrating || !copilotInput.trim()}
                onClick={() => void handleSendCopilot()}
                className="self-end"
              >
                发送
              </GrimoireButton>
            </div>
          </div>
        </aside>
      </div>
    </div>
  );
};
