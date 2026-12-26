import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { commandBus, type ModelCatalogSnapshot } from "../../Service/commandBus";
import { filterEnabledProviderModels } from "../../Service/settings/modelCatalogState";
import {
  findMatchingModelProfile,
  isSPresetOutputActive,
  isSPresetRequestActive,
  resolveEffectivePresetCapabilities,
  THEATER_LOREBOOK_POSITION_LABELS,
  THEATER_LOREBOOK_POSITION_OPTIONS,
  THEATER_LOREBOOK_POSITION_SHORT_LABELS,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterInjectionPosition,
  type TheaterLorebookEntry,
  type TheaterLorebookHitTrace,
  type TheaterLorebookPosition,
  type TheaterModelProfile,
  type TheaterOutputProtocolMode,
  type TheaterPrefillMode,
  type TheaterPreset,
  type TheaterPresetPromptCapabilities,
  type TheaterPromptAssemblyTrace,
  type TheaterPromptBlock,
  type TheaterPromptRole,
  type TheaterRegexPlacement,
  type TheaterRegexScript,
  type TheaterRoleMergeStrategy,
  type TheaterSession,
  type TheaterSPresetConfig,
  type TheaterStateSnapshot,
  type TheaterUserPersona,
  type TheaterWorldbook,
} from "../../Service/theaterApi";
import {
  theaterPresetRuntimeHost,
  type SPresetPrepareResult,
} from "../../Service/theaterPresetRuntimeHost";
import { parseTheaterInlineRuns, type TheaterWorldbookGlossTerm } from "./theaterRichText";
import { renderTheaterStyledRun } from "./TheaterStyledRun";
import {
  BUILTIN_FOLEY_PROFILES,
  theaterFoley,
  type TheaterFoleyCueId,
} from "./theaterFoley";
import {
  formatShortModelName,
  MODEL_VENDOR_OPTIONS,
  TheaterVendorLogo,
} from "./TheaterVendorLogo";
import {
  applyPalettePreset,
  createDefaultTypographyConfig,
  loadTheaterTypographyConfig,
  PARCHMENT_INK_SWATCHES,
  resolveEffectiveTavernTypography,
  saveTheaterTypographyConfig,
  SEMANTIC_ROLE_META,
  subscribeTheaterTypography,
  TYPOGRAPHY_PALETTE_PRESETS,
  type TheaterRoleStyle,
  type TheaterSemanticRole,
  type TheaterTypographyConfig,
} from "./theaterTypography";
import {
  formatCleanDecimal,
  GrimoireButton,
  GrimoireCheckbox,
} from "../Grimoire/GrimoireControls";
import { Select } from "../ui/select";
import "./TheaterFolio.css";
import { TheaterUpdatesPanel } from "./TheaterUpdatesPanel";
import {
  assetBadgeToneClass,
  buildScopePillDescriptor,
  classifyGlobalRegexScript,
  classifyTheaterPreset,
  classifyTheaterWorldbook,
  PRESET_SCOPE_QUICK_OPTIONS,
  WORLDBOOK_SCOPE_QUICK_OPTIONS,
  worldbookMatchesCardLinks,
} from "./theaterAssetBadges";

export type CodexSection =
  | "presets"
  | "worldbooks"
  | "regex"
  | "models"
  | "personas"
  | "typography"
  | "updates"
  | "inspector";

const TYPOGRAPHY_PREVIEW_SAMPLE = `【黄昏 · 旧教学楼心理社活动室】
夕阳穿过百叶窗，在木桌上拉出细长的暖金格纹。（她将刚泡好的红茶推到桌沿，眼尾弯起一道温柔的弧度）
“学弟，这本《妮可冒险谭》里夹着的『星尘胸针』，你刚才一直盯着看呢。”
（她退开半步，声音轻轻飘过来）不过学弟，你要是哪天待着觉得闷了，心理社活动室随时欢迎你来。`;

const TYPOGRAPHY_PREVIEW_TERMS: TheaterWorldbookGlossTerm[] = [
  {
    term: "心理社活动室",
    entryName: "心理社活动室",
    worldbookName: "示例世界书",
    content: "位于旧教学楼三层东侧，朝西的落地窗在黄昏时会洒满暖金色斜阳，茶柜里常备伯爵红茶。",
    category: "location",
  },
  {
    term: "红茶",
    entryName: "伯爵红茶",
    worldbookName: "记忆表册 · 物品栏",
    content: "活动室茶柜常备的暖香红茶，泡开时带着淡淡佛手柑气息。",
    category: "item",
  },
];

export interface TheaterCodexWorldbookJump {
  nonce: number;
  worldbookKey?: string;
  entryId?: string;
  entryName?: string;
}

export interface TheaterCodexViewProps {
  /** When embedded inside SettingsPanel (`星相仪`), runs standalone without requiring an active Theater session. */
  embeddedInSettings?: boolean;
  snapshot?: TheaterStateSnapshot | null;
  onSnapshotChange?: (
    updater: (prev: TheaterStateSnapshot | null) => TheaterStateSnapshot | null,
  ) => void;
  activeSession?: TheaterSession | null;
  activeCard?: TheaterCharacterCard | null;
  onRefreshState?: () => Promise<void>;
  onSessionUpdated?: (session: TheaterSession) => void;
  onClose?: () => void;
  initialSection?: CodexSection;
  initialPresetSubTab?: "basic" | "tuning" | "spreset" | "regex";
  initialWorldbookSeed?: { id: number; name: string; content: string } | null;
  initialWorldbookJump?: TheaterCodexWorldbookJump | null;
  initialModelTarget?: { provider: string; model: string } | null;
}

function createEmptySPresetConfig(): TheaterSPresetConfig {
  return {
    chatSquash: {
      enabled: false,
      role: "user",
      userPrefix: "",
      userSuffix: "",
      charPrefix: "",
      charSuffix: "",
      enableStopString: false,
      stopString: "",
      enableSquashedSeparator: false,
      squashedSeparatorString: "\n",
    },
    toolBindings: {},
    finalRequestProcessing: { enabled: false, script: "" },
    outputPreprocessing: {
      enabled: false,
      script: "",
      consumeToolCalls: false,
      toolCallFormatter: { enabled: false, script: "" },
    },
    forcedPostProcessing: { enabled: false, mode: "" },
  };
}

function formatByteSize(text?: string | null): string {
  const len = text ? new TextEncoder().encode(text).length : 0;
  if (len >= 1024) return `${(len / 1024).toFixed(1)} KB`;
  return `${len} B`;
}

function createEmptyModelProfile(provider = "", model = ""): TheaterModelProfile {
  return {
    id: "",
    provider,
    model,
    displayName: null,
    vendorLogo: null,
    temperature: null,
    topP: null,
    topK: null,
    frequencyPenalty: null,
    presencePenalty: null,
    maxTokens: null,
    contextBudgetChars: null,
    contextBudgetTokens: null,
    thinkingMode: null,
    roleMergeStrategy: null,
    prefillMode: null,
    includeStreamUsage: null,
    priceInputPerM: null,
    priceCachedInputPerM: null,
    priceOutputPerM: null,
    priceCurrency: "USD",
    notes: "",
    updatedAt: "",
  };
}

function parseOptionalNum(raw: string): number | null {
  const t = raw.trim();
  if (!t) return null;
  const n = Number(t);
  return Number.isFinite(n) ? n : null;
}

function parseOptionalInt(raw: string): number | null {
  const n = parseOptionalNum(raw);
  return n === null ? null : Math.max(0, Math.round(n));
}

function makeClientId(prefix: string): string {
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 7)}`;
}

const ROLE_LABEL: Record<TheaterPromptRole, string> = {
  system: "SYS",
  user: "USR",
  assistant: "AST",
};

const POS_LABEL: Record<TheaterLorebookPosition, string> = THEATER_LOREBOOK_POSITION_SHORT_LABELS;

export function TheaterCodexView({
  embeddedInSettings = false,
  snapshot: externalSnapshot,
  onSnapshotChange,
  activeSession = null,
  activeCard = null,
  onRefreshState,
  onSessionUpdated,
  onClose,
  initialSection = "presets",
  initialPresetSubTab,
  initialWorldbookSeed = null,
  initialWorldbookJump = null,
  initialModelTarget = null,
}: TheaterCodexViewProps) {
  const [localSnapshot, setLocalSnapshot] = useState<TheaterStateSnapshot | null>(
    externalSnapshot ?? null,
  );
  const snapshot = externalSnapshot ?? localSnapshot;

  // On-demand hydration caches for slim presets & worldbooks (deduped via in-flight refs)
  const [hydratedPresetsById, setHydratedPresetsById] = useState<Record<string, TheaterPreset>>({});
  const [hydratedWorldbooksById, setHydratedWorldbooksById] = useState<
    Record<string, TheaterWorldbook>
  >({});
  const [hydratingPresetId, setHydratingPresetId] = useState<string | null>(null);
  const [hydratingWbId, setHydratingWbId] = useState<string | null>(null);
  const presetHydratingIdsRef = useRef<Set<string>>(new Set());
  const worldbookHydratingIdsRef = useRef<Set<string>>(new Set());
  const isCodexMountedRef = useRef(true);
  useEffect(() => {
    isCodexMountedRef.current = true;
    return () => {
      isCodexMountedRef.current = false;
    };
  }, []);

  const [section, setSection] = useState<CodexSection>(initialSection);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  // Preset editor state
  const [selectedPresetId, setSelectedPresetId] = useState<string>("");
  const [presetDraft, setPresetDraft] = useState<TheaterPreset | null>(null);
  const [presetSubTab, setPresetSubTab] = useState<"basic" | "tuning" | "spreset" | "regex">(
    initialPresetSubTab ?? "basic",
  );
  const [presetRegexSearch, setPresetRegexSearch] = useState("");
  const [expandedPresetRegexId, setExpandedPresetRegexId] = useState<string | null>(null);
  const lastLoadedPresetRef = useRef<{ id: string; json: string } | null>(null);
  const presetDirtyRef = useRef(false);
  const [expandedBlockId, setExpandedBlockId] = useState<string | null>(null);
  const [promptSearch, setPromptSearch] = useState("");
  const [promptEnabledOnly, setPromptEnabledOnly] = useState(false);
  const [collapsedPromptGroups, setCollapsedPromptGroups] = useState<Record<string, boolean>>({});
  const [presetStorageEntries, setPresetStorageEntries] = useState<Record<string, string>>({});
  const [presetStorageRawJson, setPresetStorageRawJson] = useState<string>("{}");
  const [presetStorageRawError, setPresetStorageRawError] = useState<string | null>(null);
  const [presetStorageLoading, setPresetStorageLoading] = useState(false);
  const [presetStorageDirty, setPresetStorageDirty] = useState(false);
  const [expandedSpresetScript, setExpandedSpresetScript] = useState<
    "finalRequest" | "outputScript" | "toolFormatter" | null
  >(null);

  // Worldbook editor state (`"card:<id>"` for card-embedded lorebook, or worldbook.id)
  const [selectedWbKey, setSelectedWbKey] = useState<string>("");
  const [wbDraft, setWbDraft] = useState<TheaterWorldbook | null>(null);
  const [cardLoreDraft, setCardLoreDraft] = useState<TheaterLorebookEntry[]>([]);
  const [selectedEntryId, setSelectedEntryId] = useState<string>("");
  const [wbTestInput, setWbTestInput] = useState("");
  const [wbTestHits, setWbTestHits] = useState<TheaterLorebookHitTrace[] | null>(null);
  const [proseMonoMode, setProseMonoMode] = useState(false);
  const wbTextareaRef = useRef<HTMLTextAreaElement | null>(null);
  const wbScrollMapRef = useRef<Map<string, number>>(new Map());
  const presetBlockTextareaRef = useRef<HTMLTextAreaElement | null>(null);
  const presetBlockScrollMapRef = useRef<Map<string, number>>(new Map());

  // Regex editor state
  const [regexScope, setRegexScope] = useState<"global" | "card" | "preset">("global");
  const [regexPresetId, setRegexPresetId] = useState<string>("");
  const [editingRegex, setEditingRegex] = useState<TheaterRegexScript | null>(null);

  // Inspector state
  const [previewInput, setPreviewInput] = useState("");
  const [previewTrace, setPreviewTrace] = useState<TheaterPromptAssemblyTrace | null>(null);
  const [expandedTraceMsgIdx, setExpandedTraceMsgIdx] = useState<number | null>(null);
  const [previewSPresetResult, setPreviewSPresetResult] = useState<SPresetPrepareResult | null>(
    null,
  );
  const [previewPreparedMeta, setPreviewPreparedMeta] = useState<{
    source: string;
    model: string;
  } | null>(null);
  const [inspectorView, setInspectorView] = useState<"raw" | "spreset">("raw");
  const [expandedSpresetMsgIdx, setExpandedSpresetMsgIdx] = useState<number | null>(null);
  const [expandedSpresetTools, setExpandedSpresetTools] = useState(false);

  // Per-Model Profile editor state
  const [selectedModelProfileId, setSelectedModelProfileId] = useState<string>("");
  const [modelProfileDraft, setModelProfileDraft] = useState<TheaterModelProfile | null>(null);
  const [modelSubTab, setModelSubTab] = useState<"core" | "overrides">("core");
  const [presetFilterQuery, setPresetFilterQuery] = useState<string>("");
  const [presetCategoryFilter, setPresetCategoryFilter] = useState<
    "all" | "general" | "card_bound" | "dedicated" | "spreset" | "scripted"
  >("all");
  const [wbFilterQuery, setWbFilterQuery] = useState<string>("");
  const [wbCategoryFilter, setWbCategoryFilter] = useState<
    "all" | "general" | "card_bound" | "model_patch" | "gvu_plugin"
  >("all");
  const [selectedPersonaId, setSelectedPersonaId] = useState<string>("");
  const [personaDraft, setPersonaDraft] = useState<TheaterUserPersona | null>(null);
  const [codexRuntimeConfig, setCodexRuntimeConfig] = useState<
    Awaited<ReturnType<typeof commandBus.getRuntimeConfig>> | null
  >(null);
  const [codexModelCatalog, setCodexModelCatalog] = useState<ModelCatalogSnapshot | null>(null);

  // Customizable Ink Typography state (live synced across TheaterWindow & SettingsPanel)
  const [typography, setTypography] = useState<TheaterTypographyConfig>(() =>
    loadTheaterTypographyConfig(),
  );
  const [customFoleyNames, setCustomFoleyNames] = useState<
    Partial<Record<TheaterFoleyCueId, string>>
  >(() => theaterFoley.getCustomSampleNames());
  const typographySectionRef = useRef<HTMLDivElement | null>(null);
  const [isDarkCodex, setIsDarkCodex] = useState<boolean>(() => {
    if (embeddedInSettings || typeof document === "undefined") return false;
    return (
      document.body.dataset.theaterStageTheme === "nocturne" ||
      document.body.dataset.theaterStageDark === "1"
    );
  });
  const [previewSurfaceOverride, setPreviewSurfaceOverride] = useState<
    "dark" | "parchment" | null
  >(null);

  useEffect(() => {
    if (embeddedInSettings || typeof document === "undefined") {
      setIsDarkCodex(false);
      return;
    }
    const detectDarkCodex = (): boolean => {
      const stageRoot = typographySectionRef.current?.closest(
        ".theater-stage-root",
      ) as HTMLElement | null;
      if (stageRoot) {
        if (stageRoot.dataset.stageTheme === "nocturne") return true;
        return stageRoot.dataset.modernChrome === "1" && stageRoot.dataset.adaptiveDark === "1";
      }
      return (
        document.body.dataset.theaterStageTheme === "nocturne" ||
        document.body.dataset.theaterStageDark === "1"
      );
    };
    const sync = () => setIsDarkCodex(detectDarkCodex());
    sync();
    if (typeof MutationObserver === "undefined") return;
    const obs = new MutationObserver(sync);
    const stageRoot = typographySectionRef.current?.closest(".theater-stage-root");
    if (stageRoot) {
      obs.observe(stageRoot, {
        attributes: true,
        attributeFilter: ["data-stage-theme", "data-modern-chrome", "data-adaptive-dark"],
      });
    }
    obs.observe(document.body, {
      attributes: true,
      attributeFilter: ["data-theater-stage-theme", "data-theater-stage-dark"],
    });
    return () => obs.disconnect();
  }, [embeddedInSettings, section]);

  const darkAdaptedTypography = useMemo(
    () =>
      resolveEffectiveTavernTypography({
        typography,
        stageTheme: "nocturne",
      }),
    [typography],
  );
  const previewIsDark = previewSurfaceOverride
    ? previewSurfaceOverride === "dark"
    : isDarkCodex;
  const previewTypography = previewIsDark ? darkAdaptedTypography : typography;
  const darkPresetPreviewDots = useMemo(() => {
    const base = createDefaultTypographyConfig();
    const out: Record<string, [string, string, string, string]> = {};
    for (const preset of TYPOGRAPHY_PALETTE_PRESETS) {
      const adapted = resolveEffectiveTavernTypography({
        typography: applyPalettePreset(base, preset.id),
        stageTheme: "nocturne",
      });
      out[preset.id] = [
        adapted.roles.narration.color,
        adapted.roles.dialogue.color,
        adapted.roles.term.color,
        adapted.roles.location.color,
      ];
    }
    return out;
  }, []);

  useEffect(() => subscribeTheaterTypography(setTypography), []);

  useEffect(() => {
    if (typeof snapshot?.injectTypographyGuide === "boolean") {
      setTypography((prev) =>
        prev.injectTypographyGuide === snapshot.injectTypographyGuide
          ? prev
          : { ...prev, injectTypographyGuide: Boolean(snapshot.injectTypographyGuide) },
      );
    }
  }, [snapshot?.injectTypographyGuide]);

  const updateTypography = (next: TheaterTypographyConfig) => {
    setTypography(next);
    saveTheaterTypographyConfig(next);
  };

  const updateRoleStyle = (role: TheaterSemanticRole, patch: Partial<TheaterRoleStyle>) => {
    updateTypography({
      ...typography,
      presetId: "custom",
      roles: {
        ...typography.roles,
        [role]: {
          ...typography.roles[role],
          ...patch,
        },
      },
    });
  };

  const samplePreviewRuns = useMemo(
    () =>
      parseTheaterInlineRuns(TYPOGRAPHY_PREVIEW_SAMPLE, {
        worldbookTerms: typography.worldbookGlossEnabled ? TYPOGRAPHY_PREVIEW_TERMS : undefined,
        inferActionDialogue: typography.inferActionDialogue,
      }),
    [typography.worldbookGlossEnabled, typography.inferActionDialogue],
  );

  const presetImportRef = useRef<HTMLInputElement | null>(null);
  const wbImportRef = useRef<HTMLInputElement | null>(null);
  const lastConsumedWorldbookSeedIdRef = useRef<number>(0);
  const lastConsumedWorldbookJumpNonceRef = useRef<number>(0);
  const pendingJumpEntryRef = useRef<{ wbKey: string; entryId: string; entryName?: string } | null>(
    null,
  );

  useEffect(() => {
    if (
      !initialWorldbookJump ||
      initialWorldbookJump.nonce === lastConsumedWorldbookJumpNonceRef.current
    ) {
      return;
    }
    const cardKey = activeCard ? `card:${activeCard.id}` : "";
    const requestedKey = initialWorldbookJump.worldbookKey?.trim() || "";
    const targetNameLower = initialWorldbookJump.entryName?.trim().toLowerCase() || "";
    const findMatch = (entries: TheaterLorebookEntry[]): TheaterLorebookEntry | undefined => {
      if (initialWorldbookJump.entryId) {
        const byId = entries.find((e) => e.id === initialWorldbookJump.entryId);
        if (byId) return byId;
      }
      if (targetNameLower) {
        return entries.find(
          (e) =>
            (e.name ?? "").trim().toLowerCase() === targetNameLower ||
            (e.keys ?? []).some((k) => k.trim().toLowerCase() === targetNameLower),
        );
      }
      return undefined;
    };

    let resolvedWbKey = "";
    let resolvedEntryId = "";
    if (requestedKey && requestedKey === cardKey && activeCard) {
      const hit = findMatch(activeCard.lorebook ?? []);
      resolvedWbKey = cardKey;
      resolvedEntryId = hit?.id ?? activeCard.lorebook?.[0]?.id ?? "";
    } else if (requestedKey) {
      const wb = (snapshot?.worldbooks ?? []).find((w) => w.id === requestedKey);
      if (wb) {
        const hit = findMatch(wb.entries ?? []);
        resolvedWbKey = wb.id;
        resolvedEntryId = hit?.id ?? wb.entries?.[0]?.id ?? "";
      }
    }
    if (!resolvedWbKey) {
      if (activeCard && cardKey) {
        const hit = findMatch(activeCard.lorebook ?? []);
        if (hit) {
          resolvedWbKey = cardKey;
          resolvedEntryId = hit.id;
        }
      }
      if (!resolvedWbKey) {
        for (const wb of snapshot?.worldbooks ?? []) {
          const hit = findMatch(wb.entries ?? []);
          if (hit) {
            resolvedWbKey = wb.id;
            resolvedEntryId = hit.id;
            break;
          }
        }
      }
    }

    lastConsumedWorldbookJumpNonceRef.current = initialWorldbookJump.nonce;
    setSection("worldbooks");
    setWbFilterQuery("");
    if (resolvedWbKey) {
      if (resolvedEntryId || initialWorldbookJump.entryId || initialWorldbookJump.entryName) {
        pendingJumpEntryRef.current = {
          wbKey: resolvedWbKey,
          entryId: resolvedEntryId || initialWorldbookJump.entryId || "",
          entryName: initialWorldbookJump.entryName,
        };
      }
      setSelectedWbKey(resolvedWbKey);
      if (resolvedEntryId) {
        setSelectedEntryId(resolvedEntryId);
      }
    }
  }, [initialWorldbookJump, activeCard, snapshot?.worldbooks]);

  useEffect(() => {
    if (!initialWorldbookSeed || initialWorldbookSeed.id === lastConsumedWorldbookSeedIdRef.current) {
      return;
    }
    const targetCardKey = activeCard ? `card:${activeCard.id}` : "";
    const firstWb = snapshot?.worldbooks?.[0];
    if (!targetCardKey && !firstWb) return;

    lastConsumedWorldbookSeedIdRef.current = initialWorldbookSeed.id;
    setSection("worldbooks");
    const entryId = makeClientId("lore");
    const cleanName = initialWorldbookSeed.name.trim().slice(0, 24) || "摘录词条";
    const entry: TheaterLorebookEntry = {
      id: entryId,
      name: cleanName,
      keys: [cleanName],
      secondaryKeys: [],
      content: initialWorldbookSeed.content,
      priority: 10,
      order: 100,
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

    if (targetCardKey && activeCard) {
      setSelectedWbKey(targetCardKey);
      setCardLoreDraft([...(activeCard.lorebook ?? []), entry]);
      setSelectedEntryId(entryId);
      setNotice(`已带入摘录词条「${cleanName}」，调整关键词后点击保存即可生效`);
    } else if (firstWb) {
      setSelectedWbKey(firstWb.id);
      if (firstWb.slim) {
        void theaterApi
          .getWorldbook(firstWb.id)
          .then((fullWb) => {
            if (!isCodexMountedRef.current) return;
            const normalized: TheaterWorldbook = {
              ...fullWb,
              slim: false,
              entryCount: fullWb.entryCount ?? fullWb.entries.length,
            };
            setHydratedWorldbooksById((prev) => ({ ...prev, [normalized.id]: normalized }));
            setWbDraft({
              ...JSON.parse(JSON.stringify(normalized)),
              entries: [...(normalized.entries ?? []), entry],
            });
            setSelectedEntryId(entryId);
            setNotice(`已带入摘录词条「${cleanName}」，调整关键词后点击保存即可生效`);
          })
          .catch((err) => {
            if (isCodexMountedRef.current) {
              setNotice(`加载世界书失败，无法带入摘录词条：${String(err)}`);
            }
          });
      } else {
        setWbDraft({
          ...JSON.parse(JSON.stringify(firstWb)),
          entries: [...(firstWb.entries ?? []), entry],
        });
        setSelectedEntryId(entryId);
        setNotice(`已带入摘录词条「${cleanName}」，调整关键词后点击保存即可生效`);
      }
    }
  }, [initialWorldbookSeed, activeCard, snapshot?.worldbooks]);

  const reloadAll = async () => {
    if (onRefreshState) {
      await onRefreshState();
    } else {
      const next = await theaterApi.getState();
      setLocalSnapshot(next);
    }
  };

  useEffect(() => {
    if (!externalSnapshot) {
      theaterApi
        .getState()
        .then(setLocalSnapshot)
        .catch((err) => setNotice(`载入藏书阁失败：${String(err)}`));
    }
  }, [externalSnapshot]);

  useEffect(() => {
    if (activeSession?.lastPromptTrace && !previewTrace) {
      setPreviewTrace(activeSession.lastPromptTrace);
    }
  }, [activeSession?.id, activeSession?.lastPromptTrace]);

  useEffect(() => {
    if (initialPresetSubTab) {
      setPresetSubTab(initialPresetSubTab);
    }
  }, [initialPresetSubTab]);

  useEffect(() => {
    const pid = presetDraft?.id;
    if (!pid || presetSubTab !== "spreset") return;
    let cancelled = false;
    setPresetStorageLoading(true);
    setPresetStorageRawError(null);
    theaterApi
      .getPresetStorage(pid)
      .then((res) => {
        if (cancelled) return;
        const entries = res.entries ?? {};
        setPresetStorageEntries(entries);
        setPresetStorageRawJson(JSON.stringify(entries, null, 2));
        setPresetStorageDirty(false);
      })
      .catch((err) => {
        if (cancelled) return;
        setNotice(`载入预设隔离存储失败：${String(err)}`);
      })
      .finally(() => {
        if (!cancelled) setPresetStorageLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [presetDraft?.id, presetSubTab]);

  useEffect(() => {
    Promise.all([
      commandBus.getRuntimeConfig().catch(() => null),
      commandBus.getModelCatalog().catch(() => null),
    ]).then(([cfg, cat]) => {
      if (cfg) setCodexRuntimeConfig(cfg);
      if (cat) setCodexModelCatalog(cat);
    });
  }, []);

  const cards = useMemo(() => snapshot?.cards ?? [], [snapshot]);
  const sessions = useMemo(() => snapshot?.sessions ?? [], [snapshot]);
  const presets = useMemo(
    () =>
      (snapshot?.presets ?? []).map((p) => {
        if (!p.slim) return p;
        const hydrated = hydratedPresetsById[p.id];
        if (hydrated && !hydrated.slim && (!p.updatedAt || hydrated.updatedAt === p.updatedAt)) {
          return hydrated;
        }
        return p;
      }),
    [snapshot?.presets, hydratedPresetsById],
  );
  const worldbooks = useMemo(
    () =>
      (snapshot?.worldbooks ?? []).map((wb) => {
        if (!wb.slim) return wb;
        const hydrated = hydratedWorldbooksById[wb.id];
        if (hydrated && !hydrated.slim && (!wb.updatedAt || hydrated.updatedAt === wb.updatedAt)) {
          return hydrated;
        }
        return wb;
      }),
    [snapshot?.worldbooks, hydratedWorldbooksById],
  );
  const globalRegexScripts = useMemo(() => snapshot?.regexScripts ?? [], [snapshot]);

  const mergeHydratedPresetIntoSnapshot = (normalized: TheaterPreset) => {
    setHydratedPresetsById((prev) => ({ ...prev, [normalized.id]: normalized }));
    const applyUpdate = (prev: TheaterStateSnapshot | null): TheaterStateSnapshot | null => {
      if (!prev?.presets) return prev;
      const idx = prev.presets.findIndex((p) => p.id === normalized.id);
      if (idx < 0) return prev;
      const nextPresets = prev.presets.slice();
      nextPresets[idx] = normalized;
      return { ...prev, presets: nextPresets };
    };
    if (!externalSnapshot) {
      setLocalSnapshot(applyUpdate);
    }
    onSnapshotChange?.(applyUpdate);
  };

  const mergeHydratedWorldbookIntoSnapshot = (normalized: TheaterWorldbook) => {
    setHydratedWorldbooksById((prev) => ({ ...prev, [normalized.id]: normalized }));
    const applyUpdate = (prev: TheaterStateSnapshot | null): TheaterStateSnapshot | null => {
      if (!prev?.worldbooks) return prev;
      const idx = prev.worldbooks.findIndex((w) => w.id === normalized.id);
      if (idx < 0) return prev;
      const nextWorldbooks = prev.worldbooks.slice();
      nextWorldbooks[idx] = normalized;
      return { ...prev, worldbooks: nextWorldbooks };
    };
    if (!externalSnapshot) {
      setLocalSnapshot(applyUpdate);
    }
    onSnapshotChange?.(applyUpdate);
  };

  const hydrateSlimPreset = (presetId: string) => {
    if (!presetId || presetHydratingIdsRef.current.has(presetId)) return;
    presetHydratingIdsRef.current.add(presetId);
    setHydratingPresetId(presetId);
    theaterApi
      .getPreset(presetId)
      .then((fullPreset) => {
        if (!isCodexMountedRef.current) return;
        const normalized: TheaterPreset = {
          ...fullPreset,
          slim: false,
          promptCount: fullPreset.promptCount ?? fullPreset.prompts?.length ?? 0,
          regexCount: fullPreset.regexCount ?? fullPreset.regexScripts?.length ?? 0,
          helperScriptCount:
            fullPreset.helperScriptCount ?? fullPreset.tavernHelperScripts?.length ?? 0,
        };
        mergeHydratedPresetIntoSnapshot(normalized);
      })
      .catch((err) => {
        if (isCodexMountedRef.current) {
          setNotice(`按需加载预设详情失败：${String(err)}`);
        }
      })
      .finally(() => {
        presetHydratingIdsRef.current.delete(presetId);
        if (isCodexMountedRef.current) {
          setHydratingPresetId((prev) => (prev === presetId ? null : prev));
        }
      });
  };

  const hydrateSlimWorldbook = (worldbookId: string) => {
    if (!worldbookId || worldbookHydratingIdsRef.current.has(worldbookId)) return;
    worldbookHydratingIdsRef.current.add(worldbookId);
    setHydratingWbId(worldbookId);
    theaterApi
      .getWorldbook(worldbookId)
      .then((fullWb) => {
        if (!isCodexMountedRef.current) return;
        const normalized: TheaterWorldbook = {
          ...fullWb,
          slim: false,
          entryCount: fullWb.entryCount ?? fullWb.entries?.length ?? 0,
        };
        mergeHydratedWorldbookIntoSnapshot(normalized);
      })
      .catch((err) => {
        if (isCodexMountedRef.current) {
          setNotice(`按需加载世界书详情失败：${String(err)}`);
        }
      })
      .finally(() => {
        worldbookHydratingIdsRef.current.delete(worldbookId);
        if (isCodexMountedRef.current) {
          setHydratingWbId((prev) => (prev === worldbookId ? null : prev));
        }
      });
  };
  const modelProfiles = useMemo(() => snapshot?.modelProfiles ?? [], [snapshot]);
  const personas = useMemo(() => snapshot?.personas ?? [], [snapshot]);
  const cardWorldbookPrefs = useMemo(() => snapshot?.cardWorldbookPrefs ?? {}, [snapshot]);
  const cardPresetPrefs = useMemo(() => snapshot?.cardPresetPrefs ?? {}, [snapshot]);
  const defaultPersonaId = snapshot?.defaultPersonaId ?? personas[0]?.id ?? "";
  const activePresetId = snapshot?.activePresetId ?? presets[0]?.id ?? "";

  useEffect(() => {
    if (!selectedPersonaId && personas.length > 0) {
      const preferred =
        activeSession?.personaId && personas.some((p) => p.id === activeSession.personaId)
          ? activeSession.personaId
          : defaultPersonaId || personas[0].id;
      setSelectedPersonaId(preferred);
    }
  }, [personas, selectedPersonaId, activeSession?.personaId, defaultPersonaId]);

  useEffect(() => {
    const found = personas.find((p) => p.id === selectedPersonaId) ?? null;
    setPersonaDraft(found ? { ...found } : null);
  }, [selectedPersonaId, personas]);

  const handleCreatePersona = () => {
    const fresh: TheaterUserPersona = {
      id: "",
      name: "新玩家人设",
      description: "",
      avatarPath: null,
      updatedAt: "",
    };
    setSelectedPersonaId("__new__");
    setPersonaDraft(fresh);
  };

  const handleSavePersona = async () => {
    if (!personaDraft) return;
    if (!personaDraft.name.trim()) {
      setNotice("玩家人设名称不能为空");
      return;
    }
    setBusy(true);
    try {
      const saved = await theaterApi.savePersona(personaDraft);
      await reloadAll();
      setSelectedPersonaId(saved.id);
      setPersonaDraft({ ...saved });
      setNotice(`已保存玩家人设「${saved.name}」`);
    } catch (err) {
      setNotice(`保存玩家人设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleDeletePersona = async (personaId: string) => {
    if (!personaId) return;
    setBusy(true);
    try {
      await theaterApi.deletePersona(personaId);
      await reloadAll();
      setSelectedPersonaId("");
      setNotice("已删除该玩家人设档案");
    } catch (err) {
      setNotice(`删除失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleSetDefaultPersona = async (personaId: string) => {
    if (!personaId) return;
    setBusy(true);
    try {
      await theaterApi.setDefaultPersona(personaId);
      await reloadAll();
      setNotice("已设为全局默认玩家人设");
    } catch (err) {
      setNotice(`设置默认失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleBindPersonaToSession = async (personaId: string | null) => {
    if (!activeSession) return;
    setBusy(true);
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, { personaId });
      onSessionUpdated?.(updated);
      await reloadAll();
      setNotice(personaId ? "已将此人设绑定至当前篇章" : "当前篇章已恢复跟随默认玩家人设");
    } catch (err) {
      setNotice(`绑定失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const configuredModelEntries = useMemo(() => {
    const out: Array<{ provider: string; model: string }> = [];
    const seen = new Set<string>();
    const push = (provider: string, model: string) => {
      const p = provider.trim();
      const m = model.trim();
      if (!m) return;
      const key = `${p.toLowerCase()}::${m.toLowerCase()}`;
      if (seen.has(key)) return;
      seen.add(key);
      out.push({ provider: p, model: m });
    };
    if (initialModelTarget?.model) {
      push(initialModelTarget.provider, initialModelTarget.model);
    }
    if (codexRuntimeConfig?.reason_primary?.model) {
      push(
        codexRuntimeConfig.reason_primary.provider ?? "",
        codexRuntimeConfig.reason_primary.model,
      );
    }
    if (codexRuntimeConfig?.reason_backup?.model) {
      push(codexRuntimeConfig.reason_backup.provider ?? "", codexRuntimeConfig.reason_backup.model);
    }
    for (const [prov, entry] of Object.entries(codexModelCatalog?.providers ?? {})) {
      const provCfg = codexRuntimeConfig?.providers?.[prov];
      const filtered = filterEnabledProviderModels(entry.models ?? [], provCfg);
      for (const m of filtered) {
        if (m.id?.trim()) push(prov, m.id.trim());
      }
      for (const id of provCfg?.enabled_models ?? []) {
        if (id?.trim()) push(prov, id.trim());
      }
    }
    for (const [prov, provCfg] of Object.entries(codexRuntimeConfig?.providers ?? {})) {
      for (const id of provCfg.enabled_models ?? []) {
        if (id?.trim()) push(prov, id.trim());
      }
    }
    return out;
  }, [initialModelTarget, codexRuntimeConfig, codexModelCatalog]);

  // Initialize Model Profile editor draft when opening "models" tab or switching target
  useEffect(() => {
    if (initialModelTarget?.model) {
      const matched = findMatchingModelProfile(
        modelProfiles,
        initialModelTarget.provider,
        initialModelTarget.model,
      );
      if (matched) {
        setSelectedModelProfileId(matched.id);
        setModelProfileDraft(JSON.parse(JSON.stringify(matched)));
      } else {
        setSelectedModelProfileId("__new__");
        setModelProfileDraft(
          createEmptyModelProfile(initialModelTarget.provider, initialModelTarget.model),
        );
      }
      return;
    }
    if (selectedModelProfileId === "__new__") return;
    if (selectedModelProfileId && modelProfiles.some((p) => p.id === selectedModelProfileId)) {
      const found = modelProfiles.find((p) => p.id === selectedModelProfileId);
      if (found) setModelProfileDraft(JSON.parse(JSON.stringify(found)));
      return;
    }
    if (modelProfiles.length > 0) {
      setSelectedModelProfileId(modelProfiles[0].id);
      setModelProfileDraft(JSON.parse(JSON.stringify(modelProfiles[0])));
    } else if (configuredModelEntries.length > 0 && !modelProfileDraft) {
      setSelectedModelProfileId("__new__");
      setModelProfileDraft(
        createEmptyModelProfile(
          configuredModelEntries[0].provider,
          configuredModelEntries[0].model,
        ),
      );
    }
  }, [initialModelTarget, modelProfiles, selectedModelProfileId]);

  const handleSaveModelProfile = async () => {
    if (!modelProfileDraft || !modelProfileDraft.model.trim()) {
      showFlash("请填写模型 ID");
      return;
    }
    setBusy(true);
    try {
      const saved = await theaterApi.saveModelProfile(modelProfileDraft);
      setSelectedModelProfileId(saved.id);
      setModelProfileDraft(JSON.parse(JSON.stringify(saved)));
      await reloadAll();
      showFlash(`已保存「${saved.displayName || saved.model}」专属配置`);
    } catch (err) {
      showFlash(`保存模型配置失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleDeleteModelProfile = async (id: string) => {
    if (!id) return;
    setBusy(true);
    try {
      await theaterApi.deleteModelProfile(id);
      setSelectedModelProfileId("");
      setModelProfileDraft(null);
      await reloadAll();
      showFlash("已删除该模型专属配置（恢复跟随预设）");
    } catch (err) {
      showFlash(`删除失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const savedSelectedPreset = useMemo(
    () => (presetDraft?.id ? (presets.find((p) => p.id === presetDraft.id) ?? null) : null),
    [presets, presetDraft?.id],
  );
  const presetDirty = useMemo(() => {
    if (!presetDraft || !savedSelectedPreset) return false;
    return JSON.stringify(presetDraft) !== JSON.stringify(savedSelectedPreset);
  }, [presetDraft, savedSelectedPreset]);
  presetDirtyRef.current = presetDirty;

  // Sync selected preset draft without silently wiping unsaved edits on snapshot refresh
  useEffect(() => {
    if (presets.length === 0) return;
    const targetId =
      selectedPresetId && presets.some((p) => p.id === selectedPresetId)
        ? selectedPresetId
        : activeSession?.presetId && presets.some((p) => p.id === activeSession.presetId)
          ? activeSession.presetId
          : activePresetId || presets[0].id;
    const switchingPreset = targetId !== selectedPresetId;
    if (switchingPreset) {
      setSelectedPresetId(targetId);
    }
    const found = presets.find((p) => p.id === targetId);
    if (!found) return;
    if (found.slim) {
      hydrateSlimPreset(found.id);
    }
    const foundJson = JSON.stringify(found);
    const sameLoadedPreset =
      !switchingPreset &&
      presetDraft?.id === targetId &&
      lastLoadedPresetRef.current?.id === targetId;
    if (sameLoadedPreset) {
      if (presetDirtyRef.current && !presetDraft?.slim) {
        // Preserve unsaved user edits in `presetDraft` across background `reloadAll()` refreshes.
        return;
      }
      if (lastLoadedPresetRef.current?.json === foundJson) {
        return;
      }
    }
    lastLoadedPresetRef.current = { id: found.id, json: foundJson };
    setPresetDraft(JSON.parse(foundJson));
  }, [presets, selectedPresetId, activeSession?.presetId, activePresetId]);

  const handleSelectPreset = (nextId: string) => {
    if (nextId === selectedPresetId) return;
    if (presetDirtyRef.current) {
      const ok = window.confirm(
        "当前叙事预设存在未保存的修改，切换预设将放弃这些修改。确定切换？",
      );
      if (!ok) return;
    }
    setExpandedPresetRegexId(null);
    setSelectedPresetId(nextId);
  };

  // Sync selected worldbook / card lorebook draft
  useEffect(() => {
    const cardKey = activeCard ? `card:${activeCard.id}` : "";
    if (!selectedWbKey) {
      if (cardKey && (activeCard?.lorebook?.length ?? 0) > 0) {
        setSelectedWbKey(cardKey);
      } else if (worldbooks.length > 0) {
        setSelectedWbKey(worldbooks[0].id);
      } else if (cardKey) {
        setSelectedWbKey(cardKey);
      }
      return;
    }
    if (selectedWbKey.startsWith("card:") && activeCard) {
      setWbDraft(null);
      const cloned: TheaterLorebookEntry[] = JSON.parse(JSON.stringify(activeCard.lorebook ?? []));
      setCardLoreDraft(cloned);
      const pending = pendingJumpEntryRef.current;
      if (pending && pending.wbKey === selectedWbKey && cloned.some((e) => e.id === pending.entryId)) {
        pendingJumpEntryRef.current = null;
        setSelectedEntryId(pending.entryId);
      } else if (!selectedEntryId || !cloned.some((e) => e.id === selectedEntryId)) {
        setSelectedEntryId(cloned[0]?.id ?? "");
      }
    } else {
      const wb = worldbooks.find((w) => w.id === selectedWbKey);
      if (wb) {
        if (wb.slim) {
          hydrateSlimWorldbook(wb.id);
        }
        const cloned: TheaterWorldbook = JSON.parse(JSON.stringify(wb));
        setWbDraft(cloned);
        const pending = pendingJumpEntryRef.current;
        if (pending && pending.wbKey === selectedWbKey && !cloned.slim) {
          const targetNameLower = (pending.entryName ?? "").trim().toLowerCase();
          const matchedEntry =
            (pending.entryId && cloned.entries.find((e) => e.id === pending.entryId)) ||
            (targetNameLower
              ? cloned.entries.find(
                  (e) =>
                    (e.name ?? "").trim().toLowerCase() === targetNameLower ||
                    (e.keys ?? []).some((k) => k.trim().toLowerCase() === targetNameLower),
                )
              : undefined);
          pendingJumpEntryRef.current = null;
          setSelectedEntryId(matchedEntry?.id ?? cloned.entries[0]?.id ?? "");
        } else if (!selectedEntryId || !cloned.entries.some((e) => e.id === selectedEntryId)) {
          setSelectedEntryId(cloned.entries[0]?.id ?? "");
        }
      } else if (worldbooks.length > 0) {
        setSelectedWbKey(worldbooks[0].id);
      } else if (cardKey) {
        setSelectedWbKey(cardKey);
      } else {
        setWbDraft(null);
      }
    }
  }, [selectedWbKey, worldbooks, activeCard]);

  const showFlash = (msg: string) => {
    setNotice(msg);
    window.setTimeout(() => {
      setNotice((prev) => (prev === msg ? null : prev));
    }, 4200);
  };

  // ── Preset Actions ──────────────────────────────────────────────────

  const isSelectedPresetHydrating = Boolean(
    presetDraft?.slim || (selectedPresetId && hydratingPresetId === selectedPresetId),
  );

  const handleSavePreset = async () => {
    if (!presetDraft || presetDraft.slim || hydratingPresetId === presetDraft.id) {
      showFlash("预设详情正在加载中，请稍候再保存");
      return;
    }
    setBusy(true);
    try {
      const saved = await theaterApi.savePreset(presetDraft);
      const normalizedSaved: TheaterPreset = {
        ...saved,
        slim: false,
        promptCount: saved.promptCount ?? saved.prompts?.length ?? 0,
        regexCount: saved.regexCount ?? saved.regexScripts?.length ?? 0,
        helperScriptCount: saved.helperScriptCount ?? saved.tavernHelperScripts?.length ?? 0,
      };
      mergeHydratedPresetIntoSnapshot(normalizedSaved);
      const savedJson = JSON.stringify(normalizedSaved);
      lastLoadedPresetRef.current = { id: normalizedSaved.id, json: savedJson };
      setSelectedPresetId(normalizedSaved.id);
      setPresetDraft(JSON.parse(savedJson));
      await reloadAll();
      showFlash(`已保存卷轴预设「${normalizedSaved.name}」`);
    } catch (err) {
      showFlash(`保存预设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleCreatePreset = async () => {
    setBusy(true);
    try {
      let base = presetDraft ?? presets[0] ?? null;
      if (base?.slim && base.id) {
        base = await theaterApi.getPreset(base.id);
      }
      const cloned: TheaterPreset = base
        ? {
            ...JSON.parse(JSON.stringify(base)),
            id: "",
            name: `${base.name} · 副本`,
            builtin: false,
            slim: false,
            capabilities:
              base.capabilities != null
                ? { ...base.capabilities }
                : base.builtin
                  ? resolveEffectivePresetCapabilities(base)
                  : null,
            description: "自定义剧场叙事卷轴预设",
          }
        : {
            id: "",
            name: "新建叙事预设",
            description: "自定义剧场叙事卷轴预设",
            builtin: false,
            outputMode: "direct_narrative",
            roleMerge: "native",
            prefillMode: "disabled",
            assistantPrefill: "",
            sampling: {
              temperature: 0.9,
              topP: 0.95,
              maxTokens: 1800,
              contextBudgetChars: 24000,
              contextBudgetTokens: null,
              stop: [],
            },
            lorebookMaxEntries: 32,
            lorebookMaxChars: 24000,
            lorebookSemanticThreshold: 0.8,
            lorebookRecursiveDepth: 2,
            prompts: [],
            regexScripts: [],
            updatedAt: "",
          };
      const saved = await theaterApi.savePreset(cloned);
      mergeHydratedPresetIntoSnapshot({
        ...saved,
        slim: false,
        promptCount: saved.promptCount ?? saved.prompts?.length ?? 0,
        regexCount: saved.regexCount ?? saved.regexScripts?.length ?? 0,
        helperScriptCount: saved.helperScriptCount ?? saved.tavernHelperScripts?.length ?? 0,
      });
      setSelectedPresetId(saved.id);
      await reloadAll();
      showFlash(`已新建预设「${saved.name}」`);
    } catch (err) {
      showFlash(`新建预设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleDeletePreset = async (id: string) => {
    setBusy(true);
    try {
      await theaterApi.deletePreset(id);
      setSelectedPresetId("");
      await reloadAll();
      showFlash("已删除该预设");
    } catch (err) {
      showFlash(`删除失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleImportPresetFile = async (file: File) => {
    setBusy(true);
    try {
      const text = await file.text();
      const baseName = file.name.replace(/\.json$/i, "");
      const imported = await theaterApi.importPreset(text, baseName);
      setSelectedPresetId(imported.id);
      await reloadAll();
      const hasSpreset = isSPresetRequestActive(imported) || isSPresetOutputActive(imported);
      showFlash(
        `已导入酒馆预设「${imported.name}」（共 ${imported.prompts.length} 个槽位${
          hasSpreset ? " · 已识别 SPreset 隔离管线" : ""
        }）`,
      );
    } catch (err) {
      showFlash(`导入预设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleExportPresetJson = async (presetId: string, fallbackName: string) => {
    if (!presetId) return;
    setBusy(true);
    try {
      const res = await theaterApi.exportPresetJson(presetId);
      const rawJson = typeof res?.json === "string" ? res.json : "";
      if (!rawJson) {
        showFlash("导出预设失败：后端未返回有效 JSON 内容");
        return;
      }
      const filename =
        typeof res?.filename === "string" && res.filename.trim()
          ? res.filename.trim()
          : `${fallbackName || "preset"}.json`;
      const blob = new Blob([rawJson], { type: "application/json;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = filename;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      URL.revokeObjectURL(url);
      showFlash(`已导出预设 JSON：「${fallbackName || filename}」`);
    } catch (err) {
      showFlash(`导出预设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleSavePresetStorage = async () => {
    if (!presetDraft?.id) return;
    try {
      const parsed = JSON.parse(presetStorageRawJson || "{}");
      if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
        setPresetStorageRawError("存储内容必须是 JSON 键值对对象（Record<string, string>）");
        return;
      }
      const normalized: Record<string, string> = {};
      for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
        if (v === null || v === undefined) continue;
        normalized[k] = typeof v === "string" ? v : JSON.stringify(v);
      }
      setBusy(true);
      const res = await theaterApi.setPresetStorage(presetDraft.id, normalized);
      setPresetStorageEntries(res.entries ?? normalized);
      setPresetStorageRawJson(JSON.stringify(res.entries ?? normalized, null, 2));
      setPresetStorageRawError(null);
      setPresetStorageDirty(false);
      showFlash("已保存预设隔离存储（presetStorage）");
    } catch (err) {
      setPresetStorageRawError(`JSON 解析或保存失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleClearPresetStorage = async () => {
    if (!presetDraft?.id) return;
    setBusy(true);
    try {
      await theaterApi.setPresetStorage(presetDraft.id, {});
      setPresetStorageEntries({});
      setPresetStorageRawJson("{}");
      setPresetStorageRawError(null);
      setPresetStorageDirty(false);
      showFlash("已清空当前预设的隔离存储");
    } catch (err) {
      showFlash(`清空存储失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const updateCatGodOracleState = (mutator: (prev: Record<string, unknown>) => Record<string, unknown>) => {
    let currentObj: Record<string, unknown> = {
      mode: "theater",
      deepThink: false,
      chat: { autoReturn: true },
    };
    const raw = presetStorageEntries.CatGod_Oracle_State;
    if (typeof raw === "string" && raw.trim()) {
      try {
        const parsed = JSON.parse(raw);
        if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
          currentObj = parsed as Record<string, unknown>;
        }
      } catch {
        // Fallback to clean default object
      }
    }
    const nextObj = mutator(currentObj);
    const nextEntries = {
      ...presetStorageEntries,
      CatGod_Oracle_State: JSON.stringify(nextObj),
    };
    setPresetStorageEntries(nextEntries);
    setPresetStorageRawJson(JSON.stringify(nextEntries, null, 2));
    setPresetStorageRawError(null);
    setPresetStorageDirty(true);
  };

  const handleSetGlobalPreset = async (id: string) => {
    setBusy(true);
    try {
      let savedDraft = false;
      if (presetDirtyRef.current && presetDraft && !presetDraft.slim && presetDraft.id === id) {
        const saved = await theaterApi.savePreset(presetDraft);
        const normalizedSaved: TheaterPreset = {
          ...saved,
          slim: false,
          promptCount: saved.promptCount ?? saved.prompts?.length ?? 0,
          regexCount: saved.regexCount ?? saved.regexScripts?.length ?? 0,
          helperScriptCount: saved.helperScriptCount ?? saved.tavernHelperScripts?.length ?? 0,
        };
        mergeHydratedPresetIntoSnapshot(normalizedSaved);
        const savedJson = JSON.stringify(normalizedSaved);
        lastLoadedPresetRef.current = { id: normalizedSaved.id, json: savedJson };
        setPresetDraft(JSON.parse(savedJson));
        savedDraft = true;
      }
      await theaterApi.setActivePreset(id);
      await reloadAll();
      const pinnedId = activeSession?.presetId;
      if (pinnedId && pinnedId !== id) {
        const pinnedName = presets.find((p) => p.id === pinnedId)?.name ?? pinnedId;
        showFlash(
          `已${savedDraft ? "保存修改并" : ""}设为全局默认（当前篇章仍锁定在「${pinnedName}」，点「跟随全局默认」可切换）`,
        );
      } else {
        showFlash(savedDraft ? "已保存修改并设为全局默认剧场预设" : "已设为全局默认剧场预设");
      }
    } catch (err) {
      showFlash(`设置失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleBindSessionPreset = async (id: string) => {
    if (!activeSession) return;
    setBusy(true);
    try {
      let savedDraft = false;
      if (presetDirtyRef.current && presetDraft && !presetDraft.slim && presetDraft.id === id) {
        const saved = await theaterApi.savePreset(presetDraft);
        const normalizedSaved: TheaterPreset = {
          ...saved,
          slim: false,
          promptCount: saved.promptCount ?? saved.prompts?.length ?? 0,
          regexCount: saved.regexCount ?? saved.regexScripts?.length ?? 0,
          helperScriptCount: saved.helperScriptCount ?? saved.tavernHelperScripts?.length ?? 0,
        };
        mergeHydratedPresetIntoSnapshot(normalizedSaved);
        const savedJson = JSON.stringify(normalizedSaved);
        lastLoadedPresetRef.current = { id: normalizedSaved.id, json: savedJson };
        setPresetDraft(JSON.parse(savedJson));
        savedDraft = true;
      }
      const updated = await theaterApi.updateSettings(activeSession.id, { presetId: id });
      onSessionUpdated?.(updated);
      await reloadAll();
      showFlash(savedDraft ? "已保存修改并应用于当前篇章" : "已为当前篇章切换叙事预设");
    } catch (err) {
      showFlash(`切换预设失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleUnpinSessionPreset = async () => {
    if (!activeSession) return;
    setBusy(true);
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, { presetId: null });
      onSessionUpdated?.(updated);
      await reloadAll();
      showFlash("当前篇章已改为跟随全局默认预设");
    } catch (err) {
      showFlash(`取消单场预设锁定失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleSetCardBoundPreset = async (cardId: string, presetId: string | null, cardName?: string) => {
    setBusy(true);
    try {
      await theaterApi.setCardPresetPref(cardId, presetId);
      await reloadAll();
      const label = cardName || cardId;
      showFlash(
        presetId
          ? `已将预设绑定为「${label}」的专属预设（新开篇章自动使用）`
          : `已取消「${label}」的专属预设绑定`,
      );
    } catch (err) {
      showFlash(`更新角色预设绑定失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const updatePresetRegexScriptAt = (
    index: number,
    patch: Partial<TheaterRegexScript>,
  ) => {
    setPresetDraft((prev) => {
      if (!prev) return prev;
      return {
        ...prev,
        regexScripts: prev.regexScripts.map((rx, i) =>
          i === index ? { ...rx, ...patch } : rx,
        ),
      };
    });
  };

  const updatePromptBlock = (blockId: string, patch: Partial<TheaterPromptBlock>) => {
    setPresetDraft((prev) => {
      if (!prev) return prev;
      return {
        ...prev,
        prompts: prev.prompts.map((b) => (b.id === blockId ? { ...b, ...patch } : b)),
      };
    });
  };

  const movePromptBlock = (idx: number, delta: -1 | 1) => {
    setPresetDraft((prev) => {
      if (!prev) return prev;
      const nextIdx = idx + delta;
      if (nextIdx < 0 || nextIdx >= prev.prompts.length) return prev;
      const copy = [...prev.prompts];
      const [item] = copy.splice(idx, 1);
      copy.splice(nextIdx, 0, item);
      return { ...prev, prompts: copy };
    });
  };

  const addPromptBlock = (kind: "relative" | "depth0") => {
    const newId = makeClientId("blk");
    const block: TheaterPromptBlock =
      kind === "depth0"
        ? {
            id: newId,
            name: "自定义尾部约束 (@D0)",
            identifier: `custom_${newId}`,
            role: "system",
            content: "",
            enabled: true,
            marker: false,
            injectionPosition: "in_chat",
            injectionDepth: 0,
            injectionOrder: 110,
          }
        : {
            id: newId,
            name: "自定义系统槽位",
            identifier: `custom_${newId}`,
            role: "system",
            content: "",
            enabled: true,
            marker: false,
            injectionPosition: "relative",
            injectionDepth: 0,
            injectionOrder: 50,
          };
    setPresetDraft((prev) => (prev ? { ...prev, prompts: [...prev.prompts, block] } : prev));
    setExpandedBlockId(newId);
  };

  const deletePromptBlock = (blockId: string) => {
    setPresetDraft((prev) =>
      prev ? { ...prev, prompts: prev.prompts.filter((b) => b.id !== blockId) } : prev,
    );
  };

  // ── Worldbook Actions ───────────────────────────────────────────────

  const isEditingCardLore = selectedWbKey.startsWith("card:") && Boolean(activeCard);
  const isSelectedWbHydrating = Boolean(
    !isEditingCardLore &&
      (wbDraft?.slim ||
        (selectedWbKey && !selectedWbKey.startsWith("card:") && hydratingWbId === selectedWbKey)),
  );
  const currentEntries = isEditingCardLore ? cardLoreDraft : (wbDraft?.entries ?? []);
  const activeEntry = currentEntries.find((e) => e.id === selectedEntryId) ?? null;

  const activeWbEntryScrollKey =
    selectedWbKey && activeEntry ? `${selectedWbKey}:${activeEntry.id}` : "";
  const activePresetBlockScrollKey =
    selectedPresetId && expandedBlockId ? `${selectedPresetId}:${expandedBlockId}` : "";

  useLayoutEffect(() => {
    const el = wbTextareaRef.current;
    if (!el || !activeWbEntryScrollKey) return;
    el.scrollTop = wbScrollMapRef.current.get(activeWbEntryScrollKey) ?? 0;
  }, [activeWbEntryScrollKey]);

  useLayoutEffect(() => {
    const el = presetBlockTextareaRef.current;
    if (!el || !activePresetBlockScrollKey) return;
    el.scrollTop = presetBlockScrollMapRef.current.get(activePresetBlockScrollKey) ?? 0;
  }, [activePresetBlockScrollKey]);

  const updateActiveEntry = (patch: Partial<TheaterLorebookEntry>) => {
    if (!selectedEntryId) return;
    if (isEditingCardLore) {
      setCardLoreDraft((prev) =>
        prev.map((e) => (e.id === selectedEntryId ? { ...e, ...patch } : e)),
      );
    } else {
      setWbDraft((prev) =>
        prev
          ? {
              ...prev,
              entries: prev.entries.map((e) => (e.id === selectedEntryId ? { ...e, ...patch } : e)),
            }
          : prev,
      );
    }
  };

  const addLoreEntry = () => {
    const entry: TheaterLorebookEntry = {
      id: makeClientId("lore"),
      name: "新词条",
      keys: [],
      secondaryKeys: [],
      content: "",
      priority: 10,
      order: 100,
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
    if (isEditingCardLore) {
      setCardLoreDraft((prev) => [...prev, entry]);
    } else {
      setWbDraft((prev) => (prev ? { ...prev, entries: [...prev.entries, entry] } : prev));
    }
    setSelectedEntryId(entry.id);
  };

  const deleteLoreEntry = (entryId: string) => {
    if (isEditingCardLore) {
      setCardLoreDraft((prev) => prev.filter((e) => e.id !== entryId));
    } else {
      setWbDraft((prev) =>
        prev ? { ...prev, entries: prev.entries.filter((e) => e.id !== entryId) } : prev,
      );
    }
    if (selectedEntryId === entryId) {
      setSelectedEntryId("");
    }
  };

  const handleSaveWorldbook = async () => {
    if (!isEditingCardLore && (!wbDraft || wbDraft.slim || hydratingWbId === wbDraft.id)) {
      showFlash("世界书词条正在加载中，请稍候再保存");
      return;
    }
    setBusy(true);
    try {
      if (isEditingCardLore && activeCard) {
        await theaterApi.updateCardLorebook(activeCard.id, cardLoreDraft);
        await reloadAll();
        showFlash(`已保存「${activeCard.name}」卡片内嵌世界书（${cardLoreDraft.length} 条）`);
      } else if (wbDraft) {
        const saved = await theaterApi.saveWorldbook(wbDraft);
        const normalizedSaved: TheaterWorldbook = {
          ...saved,
          slim: false,
          entryCount: saved.entryCount ?? saved.entries?.length ?? 0,
        };
        mergeHydratedWorldbookIntoSnapshot(normalizedSaved);
        setSelectedWbKey(normalizedSaved.id);
        await reloadAll();
        showFlash(`已保存世界书「${normalizedSaved.name}」（${normalizedSaved.entries.length} 条）`);
      }
    } catch (err) {
      showFlash(`保存世界书失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleCreateWorldbook = async () => {
    setBusy(true);
    try {
      const saved = await theaterApi.saveWorldbook({
        id: "",
        name: "新编世界书典籍",
        description: "自定义世界观与词条设定",
        enabledGlobally: false,
        useSemantic: false,
        scanDepth: 8,
        maxEntries: 32,
        maxChars: 24000,
        entries: [],
        updatedAt: "",
      });
      setSelectedWbKey(saved.id);
      await reloadAll();
      showFlash(`已创建世界书「${saved.name}」`);
    } catch (err) {
      showFlash(`创建失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleImportWorldbookFile = async (file: File) => {
    setBusy(true);
    try {
      const text = await file.text();
      const baseName = file.name.replace(/\.json$/i, "");
      const imported = await theaterApi.importWorldbook(text, baseName);
      setSelectedWbKey(imported.id);
      await reloadAll();
      showFlash(`已导入世界书「${imported.name}」（共 ${imported.entries.length} 条词条）`);
    } catch (err) {
      showFlash(`导入世界书失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleExportWorldbook = async (wbId: string, name: string) => {
    try {
      const { contentJson } = await theaterApi.exportWorldbook(wbId);
      const blob = new Blob([contentJson], { type: "application/json;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `${name || "worldbook"}.json`;
      a.click();
      URL.revokeObjectURL(url);
      showFlash(`已导出世界书 JSON：「${name}」`);
    } catch (err) {
      showFlash(`导出失败：${String(err)}`);
    }
  };

  const handleDeleteWorldbook = async (wbId: string) => {
    setBusy(true);
    try {
      await theaterApi.deleteWorldbook(wbId);
      setSelectedWbKey("");
      await reloadAll();
      showFlash("已删除世界书");
    } catch (err) {
      showFlash(`删除失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleToggleSessionWorldbook = async (wbId: string) => {
    if (!activeSession) return;
    const current = new Set(activeSession.worldbookIds ?? []);
    if (current.has(wbId)) {
      current.delete(wbId);
    } else {
      current.add(wbId);
    }
    setBusy(true);
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, {
        worldbookIds: Array.from(current),
      });
      onSessionUpdated?.(updated);
      await reloadAll();
    } catch (err) {
      showFlash(`更新挂载失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleTestWorldbook = async () => {
    if (!selectedWbKey || !wbTestInput.trim()) return;
    setBusy(true);
    try {
      const hits = await theaterApi.testWorldbook(selectedWbKey, wbTestInput.trim());
      setWbTestHits(hits);
    } catch (err) {
      showFlash(`测试触发失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleToggleLinkedGvuRegexes = async (linkedIds: string[], enable: boolean) => {
    if (linkedIds.length === 0) return;
    setBusy(true);
    try {
      const idSet = new Set(linkedIds);
      const targets = globalRegexScripts.filter((rx) => idSet.has(rx.id));
      for (const rx of targets) {
        if (rx.enabled !== enable) {
          await theaterApi.saveRegexScript({ ...rx, enabled: enable });
        }
      }
      await reloadAll();
      showFlash(
        enable
          ? `已一键启用 ${targets.length} 条配套全局 [GVU] 正则`
          : `已一键停用 ${targets.length} 条配套全局 [GVU] 正则`,
      );
    } catch (err) {
      showFlash(`批量切换配套正则失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  // ── Regex Actions ───────────────────────────────────────────────────

  const effectiveRegexPreset = useMemo(() => {
    if (presets.length === 0) return null;
    const preferredId =
      regexPresetId ||
      selectedPresetId ||
      activeSession?.presetId ||
      activePresetId ||
      presets[0].id;
    return presets.find((p) => p.id === preferredId) ?? presets[0];
  }, [presets, regexPresetId, selectedPresetId, activeSession?.presetId, activePresetId]);

  // Auto-hydrate selected preset when browsing or editing preset-scoped regex scripts
  useEffect(() => {
    if (section === "regex" && regexScope === "preset" && effectiveRegexPreset?.slim) {
      hydrateSlimPreset(effectiveRegexPreset.id);
    }
  }, [section, regexScope, effectiveRegexPreset?.id, effectiveRegexPreset?.slim]);

  const currentRegexList =
    regexScope === "card" && activeCard
      ? (activeCard.regexScripts ?? [])
      : regexScope === "preset" && effectiveRegexPreset
        ? (effectiveRegexPreset.regexScripts ?? [])
        : globalRegexScripts;

  const handleSaveRegex = async () => {
    if (!editingRegex) return;
    setBusy(true);
    try {
      if (regexScope === "card" && activeCard) {
        const list = [...(activeCard.regexScripts ?? [])];
        const idx = list.findIndex((r) => r.id === editingRegex.id);
        const withId = editingRegex.id ? editingRegex : { ...editingRegex, id: makeClientId("rx") };
        if (idx >= 0) list[idx] = withId;
        else list.push(withId);
        await theaterApi.updateCardRegex(activeCard.id, list);
      } else if (regexScope === "preset" && effectiveRegexPreset) {
        const fullPreset = effectiveRegexPreset.slim
          ? await theaterApi.getPreset(effectiveRegexPreset.id)
          : effectiveRegexPreset;
        const list = [...(fullPreset.regexScripts ?? [])];
        const idx = list.findIndex((r) => r.id === editingRegex.id);
        const withId = editingRegex.id ? editingRegex : { ...editingRegex, id: makeClientId("rx") };
        if (idx >= 0) list[idx] = withId;
        else list.push(withId);
        const saved = await theaterApi.savePreset({ ...fullPreset, slim: false, regexScripts: list });
        mergeHydratedPresetIntoSnapshot({
          ...saved,
          slim: false,
          promptCount: saved.promptCount ?? saved.prompts?.length ?? 0,
          regexCount: saved.regexCount ?? saved.regexScripts?.length ?? 0,
          helperScriptCount: saved.helperScriptCount ?? saved.tavernHelperScripts?.length ?? 0,
        });
      } else {
        await theaterApi.saveRegexScript(editingRegex);
      }
      await reloadAll();
      setEditingRegex(null);
      showFlash(`已保存正则脚本「${editingRegex.name || "未命名"}」`);
    } catch (err) {
      showFlash(`保存正则失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleDeleteRegex = async (scriptId: string) => {
    setBusy(true);
    try {
      if (regexScope === "card" && activeCard) {
        const next = (activeCard.regexScripts ?? []).filter((r) => r.id !== scriptId);
        await theaterApi.updateCardRegex(activeCard.id, next);
      } else if (regexScope === "preset" && effectiveRegexPreset) {
        const fullPreset = effectiveRegexPreset.slim
          ? await theaterApi.getPreset(effectiveRegexPreset.id)
          : effectiveRegexPreset;
        const next = (fullPreset.regexScripts ?? []).filter((r) => r.id !== scriptId);
        const saved = await theaterApi.savePreset({ ...fullPreset, slim: false, regexScripts: next });
        mergeHydratedPresetIntoSnapshot({
          ...saved,
          slim: false,
          promptCount: saved.promptCount ?? saved.prompts?.length ?? 0,
          regexCount: saved.regexCount ?? saved.regexScripts?.length ?? 0,
          helperScriptCount: saved.helperScriptCount ?? saved.tavernHelperScripts?.length ?? 0,
        });
      } else {
        await theaterApi.deleteRegexScript(scriptId);
      }
      await reloadAll();
      if (editingRegex?.id === scriptId) setEditingRegex(null);
      showFlash("已删除正则脚本");
    } catch (err) {
      showFlash(`删除正则失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleRunPromptPreview = async () => {
    if (!activeSession) return;
    setBusy(true);
    try {
      const sampleText = previewInput.trim() || "（预览当前上下文拼装）";
      const prep = await theaterApi.prepareTurn({
        sessionId: activeSession.id,
        mode: "normal",
        text: sampleText,
      });
      setPreviewTrace(prep.trace);
      setPreviewPreparedMeta({
        source: String(prep.request?.chat_completion_source ?? ""),
        model: String(prep.request?.model ?? ""),
      });
      setExpandedTraceMsgIdx(null);
      setExpandedSpresetMsgIdx(null);

      const sp = prep.spreset;
      const shouldRunSPreset = Boolean(
        prep.spresetEnabled &&
          sp &&
          ((sp.finalRequestProcessing?.enabled && sp.finalRequestProcessing.script?.trim()) ||
            sp.chatSquash?.enabled ||
            Object.values(sp.toolBindings ?? {}).some((t) => t.enabled)),
      );
      if (shouldRunSPreset && sp) {
        try {
          const spRes = await theaterPresetRuntimeHost.prepareRequest({
            spreset: sp,
            request: prep.request,
            storage: prep.storage ?? {},
            context: prep.context,
          });
          setPreviewSPresetResult(spRes);
          setInspectorView("spreset");
        } catch (err) {
          setPreviewSPresetResult(null);
          setInspectorView("raw");
          showFlash(`SPreset 沙盒预览失败（已回退原始视图）：${String(err)}`);
        }
      } else {
        setPreviewSPresetResult(null);
        setInspectorView("raw");
      }
    } catch (err) {
      showFlash(`拼装预览失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const toggleRegexPlacement = (p: TheaterRegexPlacement) => {
    setEditingRegex((prev) => {
      if (!prev) return prev;
      const has = prev.placement.includes(p);
      const next = has ? prev.placement.filter((x) => x !== p) : [...prev.placement, p];
      return { ...prev, placement: next.length > 0 ? next : ["ai_output"] };
    });
  };

  // Shared sunlit cotton-rag parchment Grimoire tokens (archival ledger & wax-seal craft)
  const surfaceBg = embeddedInSettings
    ? "bg-[#FAF4E8]/92 border-[#C8AE82]"
    : "bg-[#F8F0E0] border-[#C5A776]";
  const cardBg = "grimoire-folio-pane";
  const inputCls = "grimoire-ledger-input";
  const selectTone = embeddedInSettings ? "parchment" : "auto";
  const proseTextareaCls = `${inputCls} !px-3.5 !py-3 ${
    proseMonoMode
      ? "font-mono !text-[12.5px] !leading-[1.7]"
      : "font-sans !text-[13.5px] !leading-[1.8] tracking-[0.015em]"
  } ${isDarkCodex ? "!text-[#D4DAE4]" : ""}`;
  const btnPrimary = "grimoire-seal-btn";
  const btnInk = "grimoire-brass-btn";
  const checkCls = "h-3.5 w-3.5 cursor-pointer accent-[#8E3535]";

  return (
    <div
      className={`theater-subpanel theater-codex-surface flex h-full min-h-0 flex-col overflow-hidden rounded-[4px] border text-[#2F2418] ${surfaceBg}`}
      style={{
        fontFamily: '"LXGW WenKai", "Noto Serif SC", Georgia, serif',
        colorScheme: embeddedInSettings ? "light" : undefined,
        boxShadow: "inset 0 0 0 1px rgba(255,253,248,0.72)",
      }}
    >
      {/* Hidden file pickers for SillyTavern JSON import */}
      <input
        ref={presetImportRef}
        type="file"
        accept=".json,application/json"
        className="hidden"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) void handleImportPresetFile(f);
          e.target.value = "";
        }}
      />
      <input
        ref={wbImportRef}
        type="file"
        accept=".json,application/json"
        className="hidden"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) void handleImportWorldbookFile(f);
          e.target.value = "";
        }}
      />

      {/* Codex Ledger Header */}
      <div className="flex flex-col gap-2 border-b border-[#DCCAA8] bg-[#F3E8D3]/80 px-3 sm:px-4 py-2.5 md:flex-row md:flex-wrap md:items-center md:justify-between">
        <div className="flex min-w-0 flex-col gap-2 md:flex-row md:items-center md:gap-4">
          <div className="flex items-center justify-between gap-2">
            <div className="flex min-w-0 items-baseline gap-2">
              <span className="shrink-0 whitespace-nowrap text-[16px] font-semibold tracking-[0.06em] text-[#2B2015]">
                藏书阁
              </span>
              <span className="hidden sm:inline truncate text-[12px] tracking-[0.1em] text-[#8E7858]">
                典籍卷轴 · 预设 / 世界书 / 正则 / 模型 / 墨韵
              </span>
            </div>
            {onClose && (
              <div className="shrink-0 md:hidden">
                <GrimoireButton variant="parchment" size="sm" onClick={onClose}>
                  返回正页
                </GrimoireButton>
              </div>
            )}
          </div>

          <nav className="flex w-full flex-nowrap items-center gap-1 overflow-x-auto pb-0.5 text-[13px] md:w-auto md:pb-0 [scrollbar-width:none]">
            {(
              [
                ["presets", `叙事预设 (${presets.length})`],
                ["worldbooks", `世界书 (${worldbooks.length})`],
                ["regex", `正则脚本 (${globalRegexScripts.length})`],
                ["models", `模型配置 (${modelProfiles.length})`],
                ["personas", `玩家人设 (${personas.length})`],
                ["typography", "墨韵排版"],
                [
                  "updates",
                  (() => {
                    const subs = snapshot?.subscriptions ?? [];
                    const pending = subs.filter((s) => s.hasUpdate).length;
                    return pending > 0 ? `更新中心 (${pending} 新)` : `更新中心 (${subs.length})`;
                  })(),
                ],
                ...(activeSession ? [["inspector", "拼装透视"] as const] : []),
              ] as const
            ).map(([key, label]) => {
              const active = section === key;
              return (
                <button
                  key={key}
                  type="button"
                  onClick={() => setSection(key)}
                  className={`shrink-0 whitespace-nowrap border-b-2 px-2.5 py-1 transition-colors cursor-pointer ${
                    active
                      ? "border-[#8E3535] font-medium text-[#7F2A2A]"
                      : "border-transparent text-[#6A5740] hover:text-[#2F2418]"
                  }`}
                >
                  {label}
                </button>
              );
            })}
          </nav>
        </div>

        <div className="flex items-center gap-2 empty:hidden">
          {notice && (
            <span className="rounded-[6px] border border-[#D4B98C] bg-[#FDF6E7] px-2.5 py-0.5 text-[12px] text-[#7A3528]">
              {notice}
            </span>
          )}
          {onClose && (
            <div className="hidden md:block">
              <GrimoireButton variant="parchment" size="sm" onClick={onClose}>
                返回正页
              </GrimoireButton>
            </div>
          )}
        </div>
      </div>

      {/* Calm 1-Line Contextual Section Guide Strip */}
      <div className="border-b border-[#E4D4B5] bg-[#FAF4E8]/85 px-4 py-1.5 text-[12px] text-[#756046]">
        {
          (
            {
              presets:
                "管理提示词拼装顺序、采样参数、输出协议与 SPreset 隔离扩展；选定某卷后可设为全局默认或仅绑定本场。",
              worldbooks:
                "按关键词或语义召回背景设定；内嵌世界书随角色卡自动生效，独立世界书可设为全局激活或按场次挂载。",
              regex:
                "全局正则作用于展示文本或发送前提示词，与预设和角色卡内正则按序叠加。",
              models:
                "按供应商与模型 ID 定制专属 Max Tokens、温度、协议兼容与单价，优先级高于预设默认采样。",
              personas:
                "管理不同剧本中的玩家身份设定与称呼，发送与渲染时自动替换 {{user}} 宏。",
              typography:
                "定制正文墨色、字号、对话与动作语义高亮、状态栏展示方式及导戏快捷词。",
              updates:
                "管理订阅的角色卡与世界书远端更新源，按需拉取最新修订。",
              inspector:
                "只读预览本场发往模型的最终提示词拼装与 SPreset 处理结果。",
            } as Record<CodexSection, string>
          )[section]
        }
      </div>

      {/* ── SECTION 1: PRESETS & PROMPT STACK ──────────────────────────── */}
      {section === "presets" && (
        <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-y-auto p-3.5 md:overflow-hidden md:grid-cols-[268px_minmax(0,1fr)]">
          {/* Left preset index */}
          <div className={`${cardBg} flex min-h-0 flex-col p-2.5`}>
            <div className="mb-2 flex items-center gap-2">
              <GrimoireButton
                variant="parchment"
                size="sm"
                onClick={handleCreatePreset}
                disabled={busy}
                className="flex-1"
              >
                + 新建
              </GrimoireButton>
              <GrimoireButton
                variant="seal"
                size="sm"
                onClick={() => presetImportRef.current?.click()}
                disabled={busy}
                className="flex-1"
              >
                导入 JSON
              </GrimoireButton>
            </div>

            <div className="mb-2 relative">
              <input
                type="search"
                value={presetFilterQuery}
                onChange={(e) => setPresetFilterQuery(e.target.value)}
                placeholder="筛选预设卷名或专用标记…"
                aria-label="筛选叙事预设"
                className={`${inputCls} !py-1.5 text-[12.5px]`}
              />
            </div>

            <div className="mb-2 flex flex-wrap gap-1.5">
              {(
                [
                  ["all", "全部"],
                  ["card_bound", "🔗 绑卡"],
                  ["general", "通用"],
                  ["dedicated", "专用"],
                  ["spreset", "SPreset"],
                  ["scripted", "含脚本"],
                ] as const
              ).map(([key, label]) => (
                <button
                  key={key}
                  type="button"
                  onClick={() => setPresetCategoryFilter(key)}
                  className={`rounded-full border px-2 py-0.5 text-[11.5px] transition-colors cursor-pointer ${
                    presetCategoryFilter === key
                      ? "border-[#9E3B49]/55 bg-[#F8E9E4] font-medium text-[#862D3A]"
                      : "border-[#DFCFAF] bg-[#FBF6EA]/70 text-[#7A6347] hover:border-[#C5A265]"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>

            <div className="min-h-0 flex-1 divide-y divide-[#E4D5B8]/70 overflow-y-auto pr-0.5">
              {(() => {
                const q = presetFilterQuery.trim().toLowerCase();
                const presetBindingCtx = { cards, cardPresetPrefs, sessions, activePresetId };
                const visiblePresets = presets.filter((p) => {
                  const cls = classifyTheaterPreset(p, presetBindingCtx);
                  if (presetCategoryFilter === "card_bound" && !cls.isCardBound) return false;
                  if (presetCategoryFilter === "general" && cls.isDedicated) return false;
                  if (presetCategoryFilter === "dedicated" && !cls.isDedicated) return false;
                  if (presetCategoryFilter === "spreset" && !cls.hasSpreset) return false;
                  if (presetCategoryFilter === "scripted" && cls.helperScriptCount === 0) {
                    return false;
                  }
                  if (!q) return true;
                  const hay = [
                    p.name,
                    cls.effectiveScopeTag,
                    ...cls.cardBinding.boundCards.map((c) => c.name),
                    ...cls.badges.map((b) => b.label),
                  ]
                    .join(" ")
                    .toLowerCase();
                  return hay.includes(q);
                });
                if (visiblePresets.length === 0) {
                  return (
                    <div className="px-2 py-4 text-center text-[12.5px] text-[#8B7659]">
                      当前筛选条件下无匹配预设
                    </div>
                  );
                }
                return visiblePresets.map((p) => {
                  const selected = p.id === selectedPresetId;
                  const isGlobal = p.id === activePresetId;
                  const isSession = activeSession?.presetId === p.id;
                  const cls = classifyTheaterPreset(p, presetBindingCtx);
                  const metaParts: string[] = [];
                  if (p.builtin) metaParts.push("内置");
                  if (activeSession && !activeSession.presetId && isGlobal) {
                    metaParts.push("本场跟随");
                  }
                  metaParts.push(p.outputMode === "direct_narrative" ? "叙事直出" : "NDJSON");
                  if (cls.cardBinding.pinnedSessionCount > 0) {
                    metaParts.push(`${cls.cardBinding.pinnedSessionCount}场锁定`);
                  }
                  return (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() => handleSelectPreset(p.id)}
                      className={`w-full px-2.5 py-2.5 text-left transition-colors cursor-pointer ${
                        selected
                          ? "bg-[#F2E3D4]/75 shadow-[inset_2px_0_0_#8E3535]"
                          : "hover:bg-[#F5EBD7]/65"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-1.5">
                        <span className="truncate text-[13px] font-medium text-[#2C2116]">
                          {p.name}
                        </span>
                        <div className="flex shrink-0 items-center gap-1">
                          {isGlobal && (
                            <span
                              title="全局默认预设"
                              className={`rounded-full border px-2 py-0.5 text-[11.5px] font-medium ${assetBadgeToneClass(
                                "emerald",
                              )}`}
                            >
                              ★ 默认
                            </span>
                          )}
                          {isSession && (
                            <span
                              title="当前篇章已锁定此预设"
                              className={`rounded-full border px-2 py-0.5 text-[11.5px] font-medium ${assetBadgeToneClass(
                                "amber",
                              )}`}
                            >
                              📌 本场
                            </span>
                          )}
                        </div>
                      </div>
                      <div className="mt-1 text-[12px] text-[#846E50]">
                        {metaParts.join(" · ")}
                        {(p.promptCount ?? p.prompts.length) > 0
                          ? ` · ${p.promptCount ?? p.prompts.length}槽`
                          : ""}
                        {p.sampling.maxTokens ? ` · ${p.sampling.maxTokens}t` : ""}
                        {(p.regexCount ?? p.regexScripts.length) > 0
                          ? ` · ${p.regexCount ?? p.regexScripts.length}正`
                          : ""}
                      </div>
                      {cls.badges.length > 0 && (
                        <div className="mt-1.5 flex flex-wrap items-center gap-1">
                          {cls.badges.map((badge, bIdx) => (
                            <span
                              key={`${p.id}_b_${bIdx}`}
                              title={badge.title}
                              className={`rounded-full border px-2 py-0.5 text-[11.5px] ${assetBadgeToneClass(
                                badge.tone,
                              )}`}
                            >
                              {badge.label}
                            </span>
                          ))}
                        </div>
                      )}
                    </button>
                  );
                });
              })()}
            </div>
          </div>

          {/* Right preset editor */}
          {presetDraft ? (
            <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden`}>
              {/* Bookish Engraved Sub-Tab Bar (`常用` | `微调`) */}
              <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[#DECBA8] bg-[#F4E9D6]/65 px-4 pt-2.5">
                <div className="grimoire-subtab-bar border-b-0">
                  <button
                    type="button"
                    onClick={() => setPresetSubTab("basic")}
                    className={`grimoire-subtab ${presetSubTab === "basic" ? "active" : ""}`}
                  >
                    <span className="text-[11.5px]">◆</span>
                    常用编排
                  </button>
                  <button
                    type="button"
                    onClick={() => setPresetSubTab("tuning")}
                    className={`grimoire-subtab ${presetSubTab === "tuning" ? "active" : ""}`}
                  >
                    <span className="text-[11.5px]">✦</span>
                    采样与协议微调
                  </button>
                  <button
                    type="button"
                    onClick={() => setPresetSubTab("spreset")}
                    className={`grimoire-subtab ${presetSubTab === "spreset" ? "active" : ""}`}
                  >
                    <span className="text-[11.5px]">✧</span>
                    <span>SPreset 扩展</span>
                    {presetDraft.spreset && (
                      <span
                        className={`ml-1 inline-block h-1.5 w-1.5 rounded-full ${
                          isSPresetRequestActive(presetDraft) || isSPresetOutputActive(presetDraft)
                            ? "bg-[#9E3B49]"
                            : "bg-[#B8A27E]"
                        }`}
                      />
                    )}
                  </button>
                  <button
                    type="button"
                    onClick={() => setPresetSubTab("regex")}
                    className={`grimoire-subtab ${presetSubTab === "regex" ? "active" : ""}`}
                  >
                    <span className="text-[11.5px]">※</span>
                    <span>
                      预设正则 (
                      {presetDraft.slim
                        ? (presetDraft.regexCount ?? presetDraft.regexScripts.length)
                        : presetDraft.regexScripts.length}
                      )
                    </span>
                  </button>
                </div>
                <div className="pb-2 text-[12px] font-mono text-[#7C684C]">
                  T={formatCleanDecimal(presetDraft.sampling.temperature)} · max=
                  {presetDraft.sampling.maxTokens ?? "默认"} · 上下文
                  {typeof presetDraft.sampling.contextBudgetTokens === "number" &&
                  presetDraft.sampling.contextBudgetTokens > 0
                    ? `${Math.round(presetDraft.sampling.contextBudgetTokens / 1000)}k tok`
                    : Number.isFinite(presetDraft.sampling.contextBudgetChars)
                      ? `${Math.round(presetDraft.sampling.contextBudgetChars / 1000)}k 字`
                      : "—"}
                </div>
              </div>

              {isSelectedPresetHydrating && (
                <div className="border-b border-[#D8C194] bg-[#FBF4E4] px-4 py-2 text-[12.5px] text-[#7D5B2B]">
                  正在按需加载预设完整槽位、正则与脚本内容，加载完成后即可编辑与保存……
                </div>
              )}

              <div className="min-h-0 flex-1 space-y-5 overflow-y-auto p-4">
                {presetSubTab === "basic" ? (
                  <>
                    {/* Row 1: Preset Name + Output Length Stamps */}
                    <div className="grid grid-cols-1 gap-4 md:grid-cols-[minmax(0,1fr)_minmax(0,1.25fr)]">
                      <div>
                        <label className="mb-1 block text-[12.5px] font-medium tracking-[0.03em] text-[#6D5A42]">
                          预设卷名
                        </label>
                        <input
                          className={inputCls}
                          value={presetDraft.name}
                          onChange={(e) => setPresetDraft({ ...presetDraft, name: e.target.value })}
                        />
                      </div>
                      <div>
                        <div className="mb-1 flex items-center justify-between gap-2">
                          <label className="text-[12.5px] font-medium tracking-[0.03em] text-[#6D5A42]">
                            单轮输出上限（Max Tokens）
                          </label>
                          <span className="text-[12px] text-[#8B7455]">
                            思考模型建议 ≥ 8192 防截断
                          </span>
                        </div>
                        <div className="flex flex-wrap items-center gap-1.5">
                          {(
                            [
                              [2048, "短章 2k"],
                              [4096, "标准 4k"],
                              [8192, "长文 8k"],
                              [16384, "超长 16k"],
                            ] as const
                          ).map(([val, lbl]) => {
                            const active = presetDraft.sampling.maxTokens === val;
                            return (
                              <button
                                key={val}
                                type="button"
                                onClick={() =>
                                  setPresetDraft({
                                    ...presetDraft,
                                    sampling: { ...presetDraft.sampling, maxTokens: val },
                                  })
                                }
                                className={`grimoire-choice-plate px-2.5 py-1 text-[12.5px] ${
                                  active ? "active text-[#7C2432] font-medium" : "text-[#584530]"
                                }`}
                              >
                                {lbl}
                              </button>
                            );
                          })}
                          <input
                            type="number"
                            step="256"
                            min="128"
                            aria-label="自定义 Max Tokens"
                            className={`${inputCls} !w-20 font-mono text-right`}
                            value={presetDraft.sampling.maxTokens ?? ""}
                            onChange={(e) =>
                              setPresetDraft({
                                ...presetDraft,
                                sampling: {
                                  ...presetDraft.sampling,
                                  maxTokens: e.target.value === "" ? null : Number(e.target.value),
                                },
                              })
                            }
                          />
                        </div>
                      </div>
                    </div>

                    {/* Row 1b: Dedicated Scope Tag / Classification Badges + Bound Cards */}
                    {(() => {
                      const draftCls = classifyTheaterPreset(presetDraft, {
                        cards,
                        cardPresetPrefs,
                        sessions,
                        activePresetId,
                      });
                      return (
                        <div className="rounded-[9px] border border-[#E2D2B4] bg-[#FBF6EA]/75 px-3.5 py-2.5 space-y-2">
                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <label className="text-[12.5px] font-medium tracking-[0.03em] text-[#6D5A42]">
                              专用标记 / 适用范围
                            </label>
                            <div className="flex flex-wrap items-center gap-1.5">
                              {draftCls.badges.map((badge, idx) => (
                                <span
                                  key={`draft_badge_${idx}`}
                                  title={badge.title}
                                  className={`rounded-full border px-2 py-0.5 text-[11.5px] ${assetBadgeToneClass(
                                    badge.tone,
                                  )}`}
                                >
                                  {badge.label}
                                </span>
                              ))}
                            </div>
                          </div>
                          {draftCls.cardBinding.boundCards.length > 0 && (
                            <div className="flex flex-wrap items-center gap-1.5 rounded-[7px] border border-[#9E3B49]/25 bg-[#F8E9E4]/55 px-2.5 py-1.5 text-[12px]">
                              <span className="font-medium text-[#7D2B36]">🔗 已绑定角色卡：</span>
                              {draftCls.cardBinding.boundCards.map((bc) => (
                                <span
                                  key={bc.id}
                                  className="inline-flex items-center gap-1 rounded-full border border-[#9E3B49]/35 bg-[#FFFDF8] px-2 py-0.5 text-[12px] text-[#7A2A34]"
                                >
                                  <span>{bc.name}</span>
                                  <button
                                    type="button"
                                    disabled={busy}
                                    onClick={() =>
                                      void handleSetCardBoundPreset(bc.id, null, bc.name)
                                    }
                                    title={`解除与「${bc.name}」的绑定`}
                                    className="text-[12px] opacity-65 hover:opacity-100 cursor-pointer"
                                  >
                                    ✕
                                  </button>
                                </span>
                              ))}
                            </div>
                          )}
                          <div className="flex flex-wrap items-center gap-1.5">
                            <input
                              className={`${inputCls} !max-w-[240px] !py-1 text-[12.5px]`}
                              placeholder={
                                draftCls.effectiveScopeTag
                                  ? `留空将自动识别为「${draftCls.effectiveScopeTag}」`
                                  : "例如：Gemini专用 / 专卡配套 / 通用"
                              }
                              value={presetDraft.scopeTag ?? ""}
                              onChange={(e) =>
                                setPresetDraft({ ...presetDraft, scopeTag: e.target.value })
                              }
                            />
                            {PRESET_SCOPE_QUICK_OPTIONS.map((opt) => {
                              const active = (presetDraft.scopeTag ?? "").trim() === opt;
                              return (
                                <button
                                  key={opt}
                                  type="button"
                                  onClick={() =>
                                    setPresetDraft({
                                      ...presetDraft,
                                      scopeTag: active ? "" : opt,
                                    })
                                  }
                                  className={`rounded-full border px-2.5 py-0.5 text-[12px] transition-colors cursor-pointer ${
                                    active
                                      ? "border-[#9E3B49]/55 bg-[#F8E9E4] font-medium text-[#862D3A]"
                                      : "border-[#DFCFAF] bg-[#FFFDF8] text-[#6E593F] hover:border-[#C5A265]"
                                  }`}
                                >
                                  {opt}
                                </button>
                              );
                            })}
                          </div>
                        </div>
                      );
                    })()}

                    {/* Row 2: Tactile Engraved Writing Style Plates */}
                    <div className="space-y-2">
                      <div className="grimoire-section-rule">
                        <span>✦</span>
                        <span>文风气质档位（一键调校采样与篇幅）</span>
                      </div>
                      <div className="grid grid-cols-2 gap-2.5 lg:grid-cols-4">
                        {(
                          [
                            {
                              label: "克制稳重",
                              sub: "写实紧扣人设 · T 0.75",
                              s: {
                                temperature: 0.75,
                                topP: 0.9,
                                maxTokens: 2048,
                                frequencyPenalty: 0.05,
                                presencePenalty: 0,
                              },
                            },
                            {
                              label: "文采均衡",
                              sub: "轻小说细腻描写 · T 0.95",
                              s: {
                                temperature: 0.95,
                                topP: 0.95,
                                maxTokens: 4096,
                                frequencyPenalty: 0.1,
                                presencePenalty: 0.05,
                              },
                            },
                            {
                              label: "戏剧张力",
                              sub: "强表现力少复读 · T 1.1",
                              s: {
                                temperature: 1.1,
                                topP: 0.95,
                                maxTokens: 4096,
                                frequencyPenalty: 0.18,
                                presencePenalty: 0.12,
                              },
                            },
                            {
                              label: "思考长文",
                              sub: "适配 Gemini / R1 · 8k",
                              s: {
                                temperature: 1.0,
                                topP: 0.95,
                                maxTokens: 8192,
                                contextBudgetChars: 48000,
                                contextBudgetTokens: null,
                                frequencyPenalty: 0,
                                presencePenalty: 0,
                              },
                            },
                          ] as const
                        ).map((p) => {
                          const isMatched =
                            presetDraft.sampling.temperature === p.s.temperature &&
                            presetDraft.sampling.maxTokens === p.s.maxTokens;
                          return (
                            <button
                              key={p.label}
                              type="button"
                              onClick={() =>
                                setPresetDraft({
                                  ...presetDraft,
                                  sampling: {
                                    ...presetDraft.sampling,
                                    ...p.s,
                                  },
                                })
                              }
                              className={`grimoire-choice-plate px-3 py-2 text-left ${
                                isMatched ? "active" : ""
                              }`}
                            >
                              <div className="flex items-center justify-between gap-1 text-[13px] font-semibold text-[#312316]">
                                <span>{p.label}</span>
                                {isMatched && <span className="text-[12px] text-[#8E3535]">✦</span>}
                              </div>
                              <div className="mt-0.5 text-[12px] text-[#7D684C]">{p.sub}</div>
                            </button>
                          );
                        })}
                      </div>
                    </div>

                    {/* Row 3: Prompt Stack */}
                    <div>
                      <div className="mb-2.5 flex flex-wrap items-center justify-between gap-2 border-b border-[#DECBA8] pb-2">
                        <div className="min-w-0">
                          <span className="text-[13.5px] font-semibold tracking-[0.04em] text-[#3A2C1D]">
                            ✦ 提示词槽位编排栈
                          </span>
                          <span className="ml-2 text-[12px] text-[#8B7658]">
                            启用 {presetDraft.prompts.filter((p) => p.enabled).length}/{presetDraft.prompts.length} 项 · 策略：
                            {presetDraft.roleMerge === "native"
                              ? "原生多角色（保留 system 破甲）"
                              : presetDraft.roleMerge === "strict_alternating"
                                ? "严格 User/Assistant 交替"
                                : presetDraft.roleMerge === "single_user"
                                  ? "合并为单条 User"
                                  : "合并相邻同角色（会降级尾部 system）"}
                          </span>
                        </div>
                        <div className="flex flex-wrap items-center gap-1.5">
                          {presetDraft.roleMerge !== "native" && (
                            <GrimoireButton
                              variant="parchment"
                              size="sm"
                              onClick={() =>
                                setPresetDraft({ ...presetDraft, roleMerge: "native" })
                              }
                              title="切回原生多角色：保留尾部 system 破甲与独立 assistant 预填锚点"
                            >
                              切原生多角色
                            </GrimoireButton>
                          )}
                          <GrimoireButton
                            variant="parchment"
                            size="sm"
                            onClick={() => addPromptBlock("relative")}
                          >
                            + 系统槽位
                          </GrimoireButton>
                          <GrimoireButton
                            variant="parchment"
                            size="sm"
                            onClick={() => addPromptBlock("depth0")}
                          >
                            + 深度注入 (@D0)
                          </GrimoireButton>
                        </div>
                      </div>

                      {/* Search & Enabled-Only Filter Bar */}
                      <div className="mb-2 flex flex-wrap items-center gap-2">
                        <input
                          type="text"
                          className={`${inputCls} !w-56 flex-1 min-w-[160px]`}
                          placeholder="搜索槽位名称 / 文本 / 角色…"
                          value={promptSearch}
                          onChange={(e) => setPromptSearch(e.target.value)}
                        />
                        <button
                          type="button"
                          onClick={() => setPromptEnabledOnly((v) => !v)}
                          className={`grimoire-choice-plate px-2.5 py-1 text-[12.5px] cursor-pointer ${
                            promptEnabledOnly ? "active text-[#7C2432] font-medium" : "text-[#584530]"
                          }`}
                        >
                          {promptEnabledOnly ? "● 仅看已启用" : "○ 仅看已启用"}
                        </button>
                        {(() => {
                          const enabledList = presetDraft.prompts.filter((p) => p.enabled);
                          const sysCnt = enabledList.filter((p) => p.role === "system").length;
                          const usrCnt = enabledList.filter((p) => p.role === "user").length;
                          const astCnt = enabledList.filter((p) => p.role === "assistant").length;
                          return (
                            <span className="text-[12px] font-mono text-[#7D684A]">
                              sys {sysCnt} · usr {usrCnt} · ast {astCnt}
                            </span>
                          );
                        })()}
                      </div>

                      {(() => {
                        const isDividerBlock = (blk: TheaterPromptBlock): boolean => {
                          if (blk.marker) return false;
                          const n = blk.name.trim();
                          const emptyBody = !blk.content.trim();
                          return (
                            /^(?:━{2,}|═{2,}|─{2,}|={3,}|-{3,}|📍|【.*】$)/.test(n) ||
                            (emptyBody && n.length > 0 && n.length <= 36)
                          );
                        };
                        const query = promptSearch.trim().toLowerCase();
                        type PromptEntry = { blk: TheaterPromptBlock; idx: number };
                        type PromptGroup = {
                          key: string;
                          title: string;
                          divider?: PromptEntry;
                          items: PromptEntry[];
                        };
                        const groups: PromptGroup[] = [];
                        let current: PromptGroup = {
                          key: "grp_default",
                          title: "基础槽位",
                          items: [],
                        };
                        presetDraft.prompts.forEach((blk, idx) => {
                          if (isDividerBlock(blk) && presetDraft.prompts.length > 14) {
                            if (current.items.length > 0 || current.divider) {
                              groups.push(current);
                            }
                            current = {
                              key: `grp_${blk.id}`,
                              title: blk.name.replace(/^[━═─=\-\s📍]+|[━═─=\-\s]+$/g, "").trim() || blk.name,
                              divider: { blk, idx },
                              items: [],
                            };
                          } else {
                            current.items.push({ blk, idx });
                          }
                        });
                        if (current.items.length > 0 || current.divider) {
                          groups.push(current);
                        }
                        const useGrouped = groups.length > 1;
                        const toggleGroupEnabled = (entries: PromptEntry[], enableAll: boolean) => {
                          const idSet = new Set(entries.map((e) => e.blk.id));
                          setPresetDraft((prev) =>
                            prev
                              ? {
                                  ...prev,
                                  prompts: prev.prompts.map((p) =>
                                    idSet.has(p.id) && !p.marker ? { ...p, enabled: enableAll } : p,
                                  ),
                                }
                              : prev,
                          );
                        };

                        return (
                          <div className="space-y-2">
                            {groups.map((grp) => {
                              const visibleItems = grp.items.filter(({ blk }) => {
                                if (promptEnabledOnly && !blk.enabled) return false;
                                if (!query) return true;
                                return (
                                  blk.name.toLowerCase().includes(query) ||
                                  blk.role.toLowerCase().includes(query) ||
                                  blk.content.toLowerCase().includes(query)
                                );
                              });
                              if (query && visibleItems.length === 0) return null;
                              if (promptEnabledOnly && visibleItems.length === 0) return null;
                              const enabledInGroup = grp.items.filter((e) => e.blk.enabled).length;
                              const isCollapsed =
                                useGrouped && !query && Boolean(collapsedPromptGroups[grp.key]);

                              return (
                                <div
                                  key={grp.key}
                                  className="rounded-lg border border-[#DFCEAE] overflow-hidden"
                                >
                                  {useGrouped && (
                                    <div className="flex items-center justify-between gap-2 bg-[#F4EBD7]/85 px-3 py-2 text-[12.5px] text-[#5C4426]">
                                      <button
                                        type="button"
                                        onClick={() =>
                                          setCollapsedPromptGroups((prev) => ({
                                            ...prev,
                                            [grp.key]: !prev[grp.key],
                                          }))
                                        }
                                        className="flex min-w-0 flex-1 items-center gap-1.5 text-left font-medium hover:text-[#7C2432] cursor-pointer"
                                      >
                                        <span className="shrink-0 text-[11.5px] text-[#8E6F42]">
                                          {isCollapsed ? "▸" : "▾"}
                                        </span>
                                        <span className="truncate">{grp.title}</span>
                                        <span className="shrink-0 font-mono text-[11.5px] text-[#8A7557]">
                                          ({enabledInGroup}/{grp.items.length})
                                        </span>
                                      </button>
                                      {grp.items.some((e) => !e.blk.marker) && (
                                        <div className="flex shrink-0 items-center gap-1.5 text-[12px]">
                                          <button
                                            type="button"
                                            onClick={() => toggleGroupEnabled(grp.items, true)}
                                            className="text-[#38487E] hover:underline cursor-pointer"
                                          >
                                            整组开
                                          </button>
                                          <span className="text-[#C5A265]/60">·</span>
                                          <button
                                            type="button"
                                            onClick={() => toggleGroupEnabled(grp.items, false)}
                                            className="text-[#8A4A36] hover:underline cursor-pointer"
                                          >
                                            整组关
                                          </button>
                                        </div>
                                      )}
                                    </div>
                                  )}
                                  {!isCollapsed && (
                                    <div className="divide-y divide-[#E4D5B8]/80">
                                      {visibleItems.map(({ blk, idx }) => {
                                        const expanded = expandedBlockId === blk.id;
                                        return (
                                          <div
                                            key={blk.id}
                                            className={`transition-colors ${
                                              blk.enabled
                                                ? "bg-[#FCF8EE]/65 hover:bg-[#F5EBD7]/55"
                                                : "bg-[#F3EBDC]/45 opacity-60"
                                            }`}
                                          >
                              <div className="flex items-center gap-2.5 px-2.5 py-2">
                                <GrimoireCheckbox
                                  checked={blk.enabled}
                                  ariaLabel={`启用或停用槽位 ${blk.name}`}
                                  onChange={(next) =>
                                    updatePromptBlock(blk.id, { enabled: next })
                                  }
                                />
                                <span className="w-6 shrink-0 font-mono text-[11.5px] text-[#9A8362]">
                                  {String(idx + 1).padStart(2, "0")}
                                </span>
                                <span
                                  className={`shrink-0 text-[12px] tracking-[0.04em] ${
                                    blk.role === "assistant"
                                      ? "text-[#8A3030]"
                                      : blk.role === "user"
                                        ? "text-[#7A5726]"
                                        : "text-[#6D5A42]"
                                  }`}
                                >
                                  〔{ROLE_LABEL[blk.role]}〕
                                </span>
                                <button
                                  type="button"
                                  onClick={() => setExpandedBlockId(expanded ? null : blk.id)}
                                  className="min-w-0 flex-1 truncate text-left text-[13px] font-medium text-[#2F2418] cursor-pointer"
                                >
                                  {blk.name}
                                </button>
                                {blk.marker && (
                                  <span className="shrink-0 text-[11.5px] italic text-[#8D7657]">
                                    〔动态锚点〕
                                  </span>
                                )}
                                {blk.injectionPosition === "in_chat" && (
                                  <span className="grimoire-stamp shrink-0 font-mono">
                                    @D{blk.injectionDepth}
                                  </span>
                                )}
                            <div className="flex items-center gap-0.5 text-[12px]">
                              <button
                                type="button"
                                onClick={() => movePromptBlock(idx, -1)}
                                disabled={idx === 0}
                                className="rounded px-1.5 py-0.5 text-[#6D5A42] hover:bg-[#EFE2CA] disabled:opacity-30 cursor-pointer"
                                title="上移"
                              >
                                ↑
                              </button>
                              <button
                                type="button"
                                onClick={() => movePromptBlock(idx, 1)}
                                disabled={idx === presetDraft.prompts.length - 1}
                                className="rounded px-1.5 py-0.5 text-[#6D5A42] hover:bg-[#EFE2CA] disabled:opacity-30 cursor-pointer"
                                title="下移"
                              >
                                ↓
                              </button>
                              <button
                                type="button"
                                onClick={() => setExpandedBlockId(expanded ? null : blk.id)}
                                className="rounded px-1.5 py-0.5 text-[#6D5A42] hover:bg-[#EFE2CA] cursor-pointer"
                              >
                                {expanded ? "收起" : "编辑"}
                              </button>
                              {!blk.marker && (
                                <button
                                  type="button"
                                  onClick={() => deletePromptBlock(blk.id)}
                                  className="rounded px-1.5 py-0.5 text-[#9B3B3B] hover:bg-[#F5E0DC] cursor-pointer"
                                  title="删除槽位"
                                >
                                  ✕
                                </button>
                              )}
                            </div>
                          </div>

                          {expanded && (
                            <div className="space-y-2.5 border-t border-[#ECE0C8] bg-[#FAF4E8]/70 p-3">
                              <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
                                <div className="col-span-2">
                                  <label className="text-[12.5px] font-medium text-[#7A664C]">槽位名称</label>
                                  <input
                                    className={inputCls}
                                    value={blk.name}
                                    onChange={(e) =>
                                      updatePromptBlock(blk.id, { name: e.target.value })
                                    }
                                  />
                                </div>
                                <div>
                                  <label className="text-[12.5px] font-medium text-[#7A664C]">角色 (Role)</label>
                                  <Select
                                    tone={selectTone}
                                    size="sm"
                                    aria-label="槽位角色"
                                    value={blk.role}
                                    onChange={(val) =>
                                      updatePromptBlock(blk.id, {
                                        role: val as TheaterPromptRole,
                                      })
                                    }
                                    options={[
                                      { value: "system", label: "system" },
                                      { value: "user", label: "user" },
                                      { value: "assistant", label: "assistant" },
                                    ]}
                                  />
                                </div>
                                <div>
                                  <label className="text-[12.5px] font-medium text-[#7A664C]">注入方式</label>
                                  <Select
                                    tone={selectTone}
                                    size="sm"
                                    aria-label="槽位注入方式"
                                    value={blk.injectionPosition}
                                    onChange={(val) =>
                                      updatePromptBlock(blk.id, {
                                        injectionPosition: val as TheaterInjectionPosition,
                                      })
                                    }
                                    options={[
                                      { value: "relative", label: "相对顺序" },
                                      { value: "in_chat", label: "对话内深度 (@D)" },
                                    ]}
                                  />
                                </div>
                              </div>

                              {blk.injectionPosition === "in_chat" && (
                                <div className="grid grid-cols-2 gap-2.5 sm:w-1/2">
                                  <div>
                                    <label className="text-[12.5px] font-medium text-[#7A664C]">
                                      深度 Depth（0 = 紧跟最新输入后）
                                    </label>
                                    <input
                                      type="number"
                                      min="0"
                                      max="32"
                                      className={inputCls}
                                      value={blk.injectionDepth}
                                      onChange={(e) =>
                                        updatePromptBlock(blk.id, {
                                          injectionDepth: Math.max(0, Number(e.target.value) || 0),
                                        })
                                      }
                                    />
                                  </div>
                                  <div>
                                    <label className="text-[12.5px] font-medium text-[#7A664C]">同深度排序 Order</label>
                                    <input
                                      type="number"
                                      className={inputCls}
                                      value={blk.injectionOrder}
                                      onChange={(e) =>
                                        updatePromptBlock(blk.id, {
                                          injectionOrder: Number(e.target.value) || 100,
                                        })
                                      }
                                    />
                                  </div>
                                </div>
                              )}

                              {(!blk.marker || blk.identifier === "postHistory") && (
                                <div>
                                  <div className="mb-1 flex items-center justify-between gap-2 text-[12px] text-[#7A664C]">
                                    <label className="font-medium">
                                      槽位文本（支持 {"{{char}}"}、{"{{user}}"}、{"{{setvar::k::v}}"}、{"{{getvar::k}}"}）
                                    </label>
                                    <div className="flex items-center gap-2 shrink-0">
                                      <span>{blk.content.length} 字</span>
                                      <button
                                        type="button"
                                        onClick={() => setProseMonoMode((v) => !v)}
                                        title={proseMonoMode ? "切换为正文无衬线字体" : "切换为等宽字体（适合查看 EJS/模板语法）"}
                                        className={`rounded border px-2 py-0.5 text-[12px] transition-colors cursor-pointer ${
                                          proseMonoMode
                                            ? isDarkCodex
                                              ? "border-[#D8B986]/55 bg-[#D8B986]/16 text-[#F3DFB8]"
                                              : "border-[#8E3535]/55 bg-[#F5E1DC] text-[#7D2828]"
                                            : isDarkCodex
                                              ? "border-white/15 bg-white/5 text-[#9CA3AF] hover:text-[#E5E7EB]"
                                              : "border-[#D6C3A0] bg-[#FAF4E8] text-[#6E5C45] hover:text-[#3A2C1D]"
                                        }`}
                                      >
                                        {proseMonoMode ? "等宽" : "正文"}
                                      </button>
                                    </div>
                                  </div>
                                  <textarea
                                    ref={presetBlockTextareaRef}
                                    rows={8}
                                    className={`${proseTextareaCls} min-h-[160px] resize-y`}
                                    placeholder="输入该槽位的系统提示词、文风要求或后置约束……"
                                    value={blk.content}
                                    onScroll={(e) => {
                                      if (selectedPresetId) {
                                        presetBlockScrollMapRef.current.set(
                                          `${selectedPresetId}:${blk.id}`,
                                          e.currentTarget.scrollTop,
                                        );
                                      }
                                    }}
                                    onChange={(e) =>
                                      updatePromptBlock(blk.id, { content: e.target.value })
                                    }
                                  />
                                </div>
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
                            })}
                          </div>
                        );
                      })()}
                    </div>
                  </>
                ) : presetSubTab === "tuning" ? (
                  /* Tuning Tab: Clean Two-Column Archival Ledger (Sampling | Protocol & Worldbook) */
                  <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
                    {/* Column A: Sampling & Context */}
                    <div className="space-y-3.5">
                      <div className="grimoire-section-rule">
                        <span>I</span>
                        <span>采样与上下文预算</span>
                      </div>
                      <div className="grid grid-cols-2 gap-3.5">
                        <div>
                          <label className="text-[12.5px] font-medium text-[#6B573F]">
                            Temperature
                          </label>
                          <input
                            type="number"
                            step="0.05"
                            min="0"
                            max="2"
                            className={`${inputCls} font-mono`}
                            value={presetDraft.sampling.temperature ?? ""}
                            onChange={(e) =>
                              setPresetDraft({
                                ...presetDraft,
                                sampling: {
                                  ...presetDraft.sampling,
                                  temperature: e.target.value === "" ? null : Number(e.target.value),
                                },
                              })
                            }
                          />
                          <div className="mt-0.5 text-[11.5px] text-[#8D7759]">
                            0~2 · 推荐 0.8~1.1
                          </div>
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#6B573F]">Top-P</label>
                          <input
                            type="number"
                            step="0.02"
                            min="0"
                            max="1"
                            className={`${inputCls} font-mono`}
                            value={presetDraft.sampling.topP ?? ""}
                            onChange={(e) =>
                              setPresetDraft({
                                ...presetDraft,
                                sampling: {
                                  ...presetDraft.sampling,
                                  topP: e.target.value === "" ? null : Number(e.target.value),
                                },
                              })
                            }
                          />
                          <div className="mt-0.5 text-[11.5px] text-[#8D7759]">
                            0~1 · 推荐 0.90~0.95
                          </div>
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#6B573F]">
                            Freq Penalty
                          </label>
                          <input
                            type="number"
                            step="0.05"
                            min="-2"
                            max="2"
                            className={`${inputCls} font-mono`}
                            value={presetDraft.sampling.frequencyPenalty ?? ""}
                            onChange={(e) =>
                              setPresetDraft({
                                ...presetDraft,
                                sampling: {
                                  ...presetDraft.sampling,
                                  frequencyPenalty:
                                    e.target.value === "" ? null : Number(e.target.value),
                                },
                              })
                            }
                          />
                          <div className="mt-0.5 text-[11.5px] text-[#8D7759]">
                            -2~2 · 轻度去复读 0~0.3
                          </div>
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#6B573F]">
                            Pres Penalty
                          </label>
                          <input
                            type="number"
                            step="0.05"
                            min="-2"
                            max="2"
                            className={`${inputCls} font-mono`}
                            value={presetDraft.sampling.presencePenalty ?? ""}
                            onChange={(e) =>
                              setPresetDraft({
                                ...presetDraft,
                                sampling: {
                                  ...presetDraft.sampling,
                                  presencePenalty:
                                    e.target.value === "" ? null : Number(e.target.value),
                                },
                              })
                            }
                          />
                          <div className="mt-0.5 text-[11.5px] text-[#8D7759]">
                            -2~2 · 鼓励新情节 0~0.25
                          </div>
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#6B573F]">
                            上下文字符预算
                          </label>
                          <input
                            type="number"
                            step="2000"
                            min="4000"
                            className={`${inputCls} font-mono`}
                            value={presetDraft.sampling.contextBudgetChars}
                            onChange={(e) =>
                              setPresetDraft({
                                ...presetDraft,
                                sampling: {
                                  ...presetDraft.sampling,
                                  contextBudgetChars: Math.max(4000, Number(e.target.value) || 24000),
                                  contextBudgetTokens: null,
                                },
                              })
                            }
                          />
                          <div className="mt-0.5 text-[11.5px] text-[#8D7759]">
                            省流 16k · 常规 24k~36k · 长记忆 60k+（编辑后自动清空下方 Token 覆盖）
                          </div>
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#6B573F]">
                            上下文 Token 上限（可选）
                          </label>
                          <input
                            type="number"
                            step="1000"
                            min="1000"
                            placeholder="自动按字符估算"
                            className={`${inputCls} font-mono`}
                            value={presetDraft.sampling.contextBudgetTokens ?? ""}
                            onChange={(e) =>
                              setPresetDraft({
                                ...presetDraft,
                                sampling: {
                                  ...presetDraft.sampling,
                                  contextBudgetTokens: parseOptionalInt(e.target.value),
                                },
                              })
                            }
                          />
                          <div className="mt-0.5 text-[11.5px] text-[#8D7759]">
                            直设真实 Token 预算（如 16000 / 32000 / 64000），优先于字符估算
                          </div>
                        </div>
                      </div>
                    </div>

                    {/* Column B: Protocol & Worldbook Budgets */}
                    <div className="space-y-3.5">
                      <div className="grimoire-section-rule">
                        <span>II</span>
                        <span>协议兼容与世界书预算</span>
                      </div>
                      <div className="space-y-3">
                        <div>
                          <label className="mb-0.5 block text-[12.5px] font-medium text-[#6B573F]">
                            演出输出协议
                          </label>
                          <Select
                            tone={selectTone}
                            size="sm"
                            aria-label="演出输出协议"
                            value={presetDraft.outputMode}
                            onChange={(val) =>
                              setPresetDraft({
                                ...presetDraft,
                                outputMode: val as TheaterOutputProtocolMode,
                              })
                            }
                            options={[
                              {
                                value: "direct_narrative",
                                label: "叙事直出 + 尾部舞台标签（推荐酒馆卡）",
                              },
                              {
                                value: "director_ndjson",
                                label: "视觉小说导演（严格 NDJSON 多节拍）",
                              },
                            ]}
                          />
                        </div>
                        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                          <div>
                            <label className="mb-0.5 block text-[12.5px] font-medium text-[#6B573F]">
                              消息角色合并策略
                            </label>
                            <Select
                              tone={selectTone}
                              size="sm"
                              aria-label="消息角色合并策略"
                              value={presetDraft.roleMerge}
                              onChange={(val) =>
                                setPresetDraft({
                                  ...presetDraft,
                                  roleMerge: val as TheaterRoleMergeStrategy,
                                })
                              }
                              options={[
                                {
                                  value: "native",
                                  label: "保持原生多角色（推荐 OpenAI / DeepSeek，保留尾部 system 破甲）",
                                },
                                {
                                  value: "merge_consecutive",
                                  label: "合并相邻同角色（会降级尾部 system 为 user）",
                                },
                                { value: "strict_alternating", label: "严格 User/Assistant 交替" },
                                { value: "single_user", label: "合并为单条 User（纯单消息兼容）" },
                              ]}
                            />
                          </div>
                          <div>
                            <label className="mb-0.5 block text-[12.5px] font-medium text-[#6B573F]">
                              末尾预填（Prefill）
                            </label>
                            <Select
                              tone={selectTone}
                              size="sm"
                              aria-label="末尾预填模式"
                              value={presetDraft.prefillMode}
                              onChange={(val) =>
                                setPresetDraft({
                                  ...presetDraft,
                                  prefillMode: val as TheaterPrefillMode,
                                })
                              }
                              options={[
                                { value: "disabled", label: "关闭预填" },
                                { value: "assistant_message", label: "尾部 Assistant 预填" },
                                { value: "fallback_user_hint", label: "兼容：尾部续写引导" },
                              ]}
                            />
                          </div>
                        </div>

                        {presetDraft.prefillMode !== "disabled" && (
                          <div>
                            <label className="mb-0.5 block text-[12.5px] font-medium text-[#6B573F]">
                              预填内容（支持 {"{{char}}"} / {"{{user}}"} 等 CBS 宏）
                            </label>
                            <textarea
                              rows={2}
                              className="grimoire-ledger-area"
                              placeholder="例如：在微凉的暮色里，"
                              value={presetDraft.assistantPrefill}
                              onChange={(e) =>
                                setPresetDraft({ ...presetDraft, assistantPrefill: e.target.value })
                              }
                            />
                          </div>
                        )}

                        <div className="grid grid-cols-3 gap-2.5">
                          <div>
                            <label className="text-[12.5px] font-medium text-[#6B573F]">
                              世界书条数
                            </label>
                            <input
                              type="number"
                              min="1"
                              max="120"
                              className={`${inputCls} font-mono`}
                              value={presetDraft.lorebookMaxEntries}
                              onChange={(e) =>
                                setPresetDraft({
                                  ...presetDraft,
                                  lorebookMaxEntries: Math.max(1, Number(e.target.value) || 32),
                                })
                              }
                            />
                          </div>
                          <div>
                            <label className="text-[12.5px] font-medium text-[#6B573F]">
                              世界书字数
                            </label>
                            <input
                              type="number"
                              step="400"
                              min="400"
                              className={`${inputCls} font-mono`}
                              value={presetDraft.lorebookMaxChars}
                              onChange={(e) =>
                                setPresetDraft({
                                  ...presetDraft,
                                  lorebookMaxChars: Math.max(400, Number(e.target.value) || 24000),
                                })
                              }
                            />
                          </div>
                          <div>
                            <label className="text-[12.5px] font-medium text-[#6B573F]">
                              递归层数
                            </label>
                            <input
                              type="number"
                              min="0"
                              max="4"
                              className={`${inputCls} font-mono`}
                              value={presetDraft.lorebookRecursiveDepth}
                              onChange={(e) =>
                                setPresetDraft({
                                  ...presetDraft,
                                  lorebookRecursiveDepth: Math.max(
                                    0,
                                    Math.min(4, Number(e.target.value) || 0),
                                  ),
                                })
                              }
                            />
                          </div>
                        </div>
                      </div>
                    </div>

                    {/* Explicit Prompt-Assembly Capabilities (`PresetPromptCapabilities`) */}
                    <div className="lg:col-span-2 rounded-[9px] border border-[#DECBA8] bg-[#FBF6EA]/85 p-3.5 space-y-2.5">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="text-[12.5px] text-[#8E3535]">✦</span>
                          <span className="text-[13px] font-semibold tracking-[0.04em] text-[#3A2C1D]">
                            底层组装策略（显式能力开关）
                          </span>
                          <span className="rounded-full border border-[#D4BF99] bg-[#F4EBD7] px-2 py-0.5 text-[11.5px] text-[#7A6347]">
                            {presetDraft.capabilities
                              ? "已自定义策略"
                              : presetDraft.builtin
                                ? "跟随内置预设默认"
                                : "跟随外部预设默认"}
                          </span>
                        </div>
                        <GrimoireButton
                          variant="parchment"
                          size="xs"
                          disabled={!presetDraft.capabilities}
                          onClick={() =>
                            setPresetDraft({
                              ...presetDraft,
                              capabilities: null,
                            })
                          }
                        >
                          恢复默认策略
                        </GrimoireButton>
                      </div>
                      {(() => {
                        const effectiveCaps = resolveEffectivePresetCapabilities(presetDraft);
                        const updateCap = (
                          key: keyof TheaterPresetPromptCapabilities,
                          checked: boolean,
                        ) => {
                          setPresetDraft({
                            ...presetDraft,
                            capabilities: {
                              ...effectiveCaps,
                              [key]: checked,
                            },
                          });
                        };
                        const capItems: Array<{
                          key: keyof TheaterPresetPromptCapabilities;
                          label: string;
                          hint: string;
                        }> = [
                          {
                            key: "injectStageProtocol",
                            label: "注入舞台演出标签与氛围指令",
                            hint: "控制 # 舞台直出协议、@D1 舞台状态与续写锚点注入",
                          },
                          {
                            key: "wrapMarkerHeaders",
                            label: "自动包裹中文槽位标题",
                            hint: "为角色档案、世界观设定等动态锚点补充中文 Markdown 标题",
                          },
                          {
                            key: "preferRawHistory",
                            label: "历史上下文保留原始标签",
                            hint: "优先回传 rawOutput 原始文本（外部酒馆预设/思维链卡推荐开启）",
                          },
                          {
                            key: "sinkDynamicLoreToTail",
                            label: "动态绿灯世界书沉底至 @D1 保缓存",
                            hint: "将非常驻关键词触发词条沉底至对话尾部，提高前缀 KV Cache 命中率",
                          },
                        ];
                        return (
                          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                            {capItems.map((item) => (
                              <label
                                key={item.key}
                                className="flex items-start gap-2 rounded-[7px] border border-[#E5D6B8]/85 bg-[#FFFDF8]/90 px-2.5 py-2 cursor-pointer hover:border-[#C8AD7E] transition-colors"
                              >
                                <GrimoireCheckbox
                                  checked={effectiveCaps[item.key]}
                                  onChange={(checked) => updateCap(item.key, checked)}
                                  ariaLabel={item.label}
                                  className="mt-0.5 shrink-0"
                                />
                                <div className="min-w-0">
                                  <div className="text-[12.5px] font-medium text-[#2F2317]">
                                    {item.label}
                                  </div>
                                  <div className="mt-0.5 text-[12px] leading-snug text-[#846E50]">
                                    {item.hint}
                                  </div>
                                </div>
                              </label>
                            ))}
                          </div>
                        );
                      })()}
                    </div>
                  </div>
                ) : presetSubTab === "spreset" ? (
                  /* ── SUB-TAB 3: SPRESET EXTENSION & ISOLATED STORAGE ─────────── */
                  <div className="space-y-4">
                    {!presetDraft.spreset ? (
                      <div className="rounded-[10px] border border-[#DECBA8] bg-[#FBF6EA]/90 p-5 text-center space-y-2.5">
                        <div className="text-[13.5px] font-medium text-[#3A2B1D]">
                          当前预设未包含 <code className="font-mono text-[12.5px]">extensions.SPreset</code> 扩展
                        </div>
                        <p className="mx-auto max-w-lg text-[12.5px] leading-relaxed text-[#7A6448]">
                          本预设仅使用原生提示词槽位与正则脚本，运行期零沙盒开销。若导入包含 SPreset（如喵赛亚
                          <code className="font-mono text-[12px]"> Meowssiah</code>）的酒馆预设 JSON，系统会自动识别请求终审脚本、虚拟工具绑定与流式输出格式化器。
                        </p>
                        <div className="pt-1">
                          <GrimoireButton
                            variant="parchment"
                            size="sm"
                            onClick={() =>
                              setPresetDraft({
                                ...presetDraft,
                                spresetEnabled: true,
                                spreset: createEmptySPresetConfig(),
                              })
                            }
                          >
                            + 手动初始化空 SPreset 配置
                          </GrimoireButton>
                        </div>
                      </div>
                    ) : (() => {
                      const sp = presetDraft.spreset;
                      const masterEnabled = presetDraft.spresetEnabled !== false;
                      const toolEntries = Object.entries(sp.toolBindings ?? {});
                      const hasCatGodConfig =
                        "CatGod_Oracle_State" in presetStorageEntries ||
                        "soliumbra_reply" in (sp.toolBindings ?? {}) ||
                        toolEntries.some(([, t]) => t.name === "soliumbra_reply");
                      let catGodState: {
                        mode?: string;
                        deepThink?: boolean;
                        chat?: { autoReturn?: boolean };
                      } = { mode: "theater", deepThink: false, chat: { autoReturn: true } };
                      if (presetStorageEntries.CatGod_Oracle_State) {
                        try {
                          const parsed = JSON.parse(presetStorageEntries.CatGod_Oracle_State);
                          if (parsed && typeof parsed === "object") {
                            catGodState = {
                              mode: typeof parsed.mode === "string" ? parsed.mode : "theater",
                              deepThink: Boolean(parsed.deepThink),
                              chat: {
                                autoReturn:
                                  parsed.chat && typeof parsed.chat.autoReturn === "boolean"
                                    ? parsed.chat.autoReturn
                                    : true,
                              },
                            };
                          }
                        } catch {
                          // keep fallback
                        }
                      }
                      const updateSP = (patch: Partial<TheaterSPresetConfig>) => {
                        setPresetDraft({
                          ...presetDraft,
                          spreset: { ...sp, ...patch },
                        });
                      };
                      return (
                        <>
                          {/* Master Switch */}
                          <div className="flex flex-wrap items-center justify-between gap-3 rounded-[10px] border border-[#D8C19A] bg-[#F7EEDC]/90 px-4 py-3">
                            <div className="flex items-start gap-2.5">
                              <GrimoireCheckbox
                                checked={masterEnabled}
                                onChange={(checked) =>
                                  setPresetDraft({ ...presetDraft, spresetEnabled: checked })
                                }
                                ariaLabel="启用 SPreset 扩展管线"
                                className="mt-0.5 shrink-0"
                              />
                              <div>
                                <div className="flex items-center gap-2 text-[13.5px] font-medium text-[#2F2317]">
                                  <span>启用 SPreset 隔离管线</span>
                                  <span
                                    className={`rounded-full px-2 py-0.5 text-[11.5px] font-medium ${
                                      masterEnabled
                                        ? "bg-[#9E3B49]/12 text-[#862D3A]"
                                        : "bg-[#E7DAC2] text-[#7A6448]"
                                    }`}
                                  >
                                    {masterEnabled ? "隔离沙盒生效" : "已旁路"}
                                  </span>
                                </div>
                                <div className="mt-0.5 text-[12px] text-[#755F44]">
                                  所有脚本仅在跨源隔离沙盒（<code className="font-mono text-[12px]">elaina-sandbox</code>）中按需执行，不注入宿主 DOM，不加载远程 URL；关闭后立即回退为原生纯槽位拼装（记得点击「保存卷轴修改」生效）。
                                </div>
                              </div>
                            </div>
                            {presetDirty && (
                              <div className="flex items-center gap-2 shrink-0">
                                <span className="rounded-full border border-[#C67B5C]/55 bg-[#FBF0EA] px-2 py-0.5 text-[12px] font-medium text-[#8C3726]">
                                  有未保存改动
                                </span>
                                <GrimoireButton
                                  variant="seal"
                                  size="xs"
                                  disabled={busy || isSelectedPresetHydrating}
                                  onClick={() => void handleSavePreset()}
                                >
                                  立即保存
                                </GrimoireButton>
                              </div>
                            )}
                          </div>

                          {/* 4 Module Cards */}
                          <div
                            className={`grid grid-cols-1 gap-3 lg:grid-cols-2 transition-opacity ${
                              masterEnabled ? "opacity-100" : "opacity-55"
                            }`}
                          >
                            {/* 1. FinalRequestProcessing */}
                            <div className="rounded-[9px] border border-[#DFCEB0] bg-[#FFFDF8] p-3.5 space-y-2">
                              <div className="flex items-center justify-between gap-2">
                                <div className="flex items-center gap-2">
                                  <GrimoireCheckbox
                                    checked={Boolean(sp.finalRequestProcessing?.enabled)}
                                    onChange={(checked) =>
                                      updateSP({
                                        finalRequestProcessing: {
                                          ...(sp.finalRequestProcessing ?? { enabled: false, script: "" }),
                                          enabled: checked,
                                        },
                                      })
                                    }
                                    ariaLabel="启用 FinalRequestProcessing"
                                  />
                                  <span className="text-[13px] font-medium text-[#2F2317]">
                                    请求终审脚本 (FinalRequestProcessing)
                                  </span>
                                </div>
                                <span className="rounded bg-[#F3E9D6] px-2 py-0.5 font-mono text-[11.5px] text-[#7A6347]">
                                  {formatByteSize(sp.finalRequestProcessing?.script)}
                                </span>
                              </div>
                              <p className="text-[12px] leading-relaxed text-[#7A6448]">
                                在发包前改写 <code className="font-mono">messages[]</code>、注入虚拟工具声明、思维签名与路由参数。
                              </p>
                              {sp.finalRequestProcessing?.script?.trim() ? (
                                <button
                                  type="button"
                                  onClick={() =>
                                    setExpandedSpresetScript((cur) =>
                                      cur === "finalRequest" ? null : "finalRequest",
                                    )
                                  }
                                  className="text-[12px] text-[#38487E] hover:underline cursor-pointer"
                                >
                                  {expandedSpresetScript === "finalRequest"
                                    ? "收起脚本源码 ▲"
                                    : "检视脚本源码（只读）▾"}
                                </button>
                              ) : (
                                <div className="text-[12px] text-[#9A8569]">未配置脚本</div>
                              )}
                              {expandedSpresetScript === "finalRequest" && (
                                <pre className="max-h-56 overflow-auto rounded border border-[#E5D6B8] bg-[#FAF4E8] p-2.5 font-mono text-[12px] leading-relaxed text-[#3B2E20]">
                                  {sp.finalRequestProcessing?.script}
                                </pre>
                              )}
                            </div>

                            {/* 2. ToolBindings */}
                            <div className="rounded-[9px] border border-[#DFCEB0] bg-[#FFFDF8] p-3.5 space-y-2">
                              <div className="flex items-center justify-between gap-2">
                                <span className="text-[13px] font-medium text-[#2F2317]">
                                  虚拟工具绑定 (ToolBindings)
                                </span>
                                <span className="rounded bg-[#EEF1FA] px-2 py-0.5 font-mono text-[11.5px] text-[#38487E]">
                                  {toolEntries.filter(([, t]) => t.enabled).length} / {toolEntries.length} 启用
                                </span>
                              </div>
                              {toolEntries.length === 0 ? (
                                <p className="text-[12px] text-[#8E795D]">
                                  当前预设未声明静态 ToolBindings（脚本仍可在请求终审阶段动态注入工具）。
                                </p>
                              ) : (
                                <div className="space-y-1.5">
                                  {toolEntries.map(([name, tool]) => {
                                    const paramObj =
                                      tool.parameters &&
                                      typeof tool.parameters === "object" &&
                                      "properties" in tool.parameters &&
                                      tool.parameters.properties &&
                                      typeof tool.parameters.properties === "object"
                                        ? Object.keys(tool.parameters.properties as Record<string, unknown>)
                                        : [];
                                    return (
                                      <div
                                        key={name}
                                        className="rounded border border-[#EAE0CC] bg-[#FAF5EA]/80 px-2.5 py-2"
                                      >
                                        <div className="flex items-center justify-between gap-2">
                                          <div className="flex items-center gap-2 min-w-0">
                                            <GrimoireCheckbox
                                              checked={Boolean(tool.enabled)}
                                              onChange={(checked) =>
                                                updateSP({
                                                  toolBindings: {
                                                    ...sp.toolBindings,
                                                    [name]: { ...tool, enabled: checked },
                                                  },
                                                })
                                              }
                                              ariaLabel={`启用工具 ${name}`}
                                            />
                                            <code className="truncate font-mono text-[12.5px] font-semibold text-[#38487E]">
                                              {tool.name || name}
                                            </code>
                                          </div>
                                          {paramObj.length > 0 && (
                                            <span className="shrink-0 font-mono text-[11.5px] text-[#7D694D]">
                                              {paramObj.length} 字段
                                            </span>
                                          )}
                                        </div>
                                        {paramObj.length > 0 && (
                                          <div className="mt-1 truncate font-mono text-[11.5px] text-[#877155]">
                                            参数：{paramObj.join(", ")}
                                          </div>
                                        )}
                                      </div>
                                    );
                                  })}
                                </div>
                              )}
                            </div>

                            {/* 3. OutputPreprocessing */}
                            <div className="rounded-[9px] border border-[#DFCEB0] bg-[#FFFDF8] p-3.5 space-y-2">
                              <div className="flex items-center justify-between gap-2">
                                <div className="flex items-center gap-2">
                                  <GrimoireCheckbox
                                    checked={Boolean(sp.outputPreprocessing?.enabled)}
                                    onChange={(checked) =>
                                      updateSP({
                                        outputPreprocessing: {
                                          ...sp.outputPreprocessing,
                                          enabled: checked,
                                        },
                                      })
                                    }
                                    ariaLabel="启用 OutputPreprocessing"
                                  />
                                  <span className="text-[13px] font-medium text-[#2F2317]">
                                    输出预处理与工具流格式化 (OutputPreprocessing)
                                  </span>
                                </div>
                                <span className="rounded bg-[#F3E9D6] px-2 py-0.5 font-mono text-[11.5px] text-[#7A6347]">
                                  {formatByteSize(sp.outputPreprocessing?.toolCallFormatter?.script)} /{" "}
                                  {formatByteSize(sp.outputPreprocessing?.script)}
                                </span>
                              </div>
                              <div className="flex flex-wrap items-center gap-4 text-[12.5px] text-[#5C4934]">
                                <label className="inline-flex items-center gap-1.5 cursor-pointer">
                                  <GrimoireCheckbox
                                    checked={Boolean(sp.outputPreprocessing?.consumeToolCalls)}
                                    onChange={(checked) =>
                                      updateSP({
                                        outputPreprocessing: {
                                          ...sp.outputPreprocessing,
                                          consumeToolCalls: checked,
                                        },
                                      })
                                    }
                                    ariaLabel="消费工具调用为正文"
                                  />
                                  <span>消费 tool_calls</span>
                                </label>
                                <label className="inline-flex items-center gap-1.5 cursor-pointer">
                                  <GrimoireCheckbox
                                    checked={Boolean(sp.outputPreprocessing?.toolCallFormatter?.enabled)}
                                    onChange={(checked) =>
                                      updateSP({
                                        outputPreprocessing: {
                                          ...sp.outputPreprocessing,
                                          toolCallFormatter: {
                                            ...(sp.outputPreprocessing?.toolCallFormatter ?? {
                                              enabled: false,
                                              script: "",
                                            }),
                                            enabled: checked,
                                          },
                                        },
                                      })
                                    }
                                    ariaLabel="启用 toolCallFormatter"
                                  />
                                  <span>启用 toolCallFormatter</span>
                                </label>
                              </div>
                              <div className="flex flex-wrap items-center gap-3 text-[12px]">
                                {sp.outputPreprocessing?.toolCallFormatter?.script?.trim() && (
                                  <button
                                    type="button"
                                    onClick={() =>
                                      setExpandedSpresetScript((cur) =>
                                        cur === "toolFormatter" ? null : "toolFormatter",
                                      )
                                    }
                                    className="text-[#38487E] hover:underline cursor-pointer"
                                  >
                                    {expandedSpresetScript === "toolFormatter"
                                      ? "收起 toolCallFormatter ▲"
                                      : "查看 toolCallFormatter ▾"}
                                  </button>
                                )}
                                {sp.outputPreprocessing?.script?.trim() && (
                                  <button
                                    type="button"
                                    onClick={() =>
                                      setExpandedSpresetScript((cur) =>
                                        cur === "outputScript" ? null : "outputScript",
                                      )
                                    }
                                    className="text-[#38487E] hover:underline cursor-pointer"
                                  >
                                    {expandedSpresetScript === "outputScript"
                                      ? "收起输出清理脚本 ▲"
                                      : "查看输出清理脚本 ▾"}
                                  </button>
                                )}
                              </div>
                              {expandedSpresetScript === "toolFormatter" && (
                                <pre className="max-h-56 overflow-auto rounded border border-[#E5D6B8] bg-[#FAF4E8] p-2.5 font-mono text-[12px] leading-relaxed text-[#3B2E20]">
                                  {sp.outputPreprocessing?.toolCallFormatter?.script}
                                </pre>
                              )}
                              {expandedSpresetScript === "outputScript" && (
                                <pre className="max-h-56 overflow-auto rounded border border-[#E5D6B8] bg-[#FAF4E8] p-2.5 font-mono text-[12px] leading-relaxed text-[#3B2E20]">
                                  {sp.outputPreprocessing?.script}
                                </pre>
                              )}
                            </div>

                            {/* 4. ChatSquash */}
                            <div className="rounded-[9px] border border-[#DFCEB0] bg-[#FFFDF8] p-3.5 space-y-2">
                              <div className="flex items-center justify-between gap-2">
                                <div className="flex items-center gap-2">
                                  <GrimoireCheckbox
                                    checked={Boolean(sp.chatSquash?.enabled)}
                                    onChange={(checked) =>
                                      updateSP({
                                        chatSquash: {
                                          ...sp.chatSquash,
                                          enabled: checked,
                                        },
                                      })
                                    }
                                    ariaLabel="启用 ChatSquash"
                                  />
                                  <span className="text-[13px] font-medium text-[#2F2317]">
                                    消息压平 (ChatSquash)
                                  </span>
                                </div>
                                <span className="rounded bg-[#F3E9D6] px-2 py-0.5 font-mono text-[11.5px] text-[#7A6347]">
                                  role={sp.chatSquash?.role || "user"}
                                </span>
                              </div>
                              <p className="text-[12px] leading-relaxed text-[#7A6448]">
                                将多轮历史对话按预设前缀/分隔符压平为单条消息；停用时保持原生消息数组，仅由请求终审脚本接管。
                              </p>
                              {sp.chatSquash?.stopString && (
                                <div className="font-mono text-[12px] text-[#7D684A]">
                                  stopString: {JSON.stringify(sp.chatSquash.stopString)}
                                </div>
                              )}
                            </div>
                          </div>

                          {/* Isolated presetStorage (`localStorage` shim) */}
                          <div className="space-y-3 rounded-[10px] border border-[#DECBA8] bg-[#FBF6EA]/90 p-3.5">
                            <div className="grimoire-section-rule justify-between">
                              <div className="flex items-center gap-2">
                                <span>III</span>
                                <span>预设隔离配置存储（presetStorage / localStorage 垫片）</span>
                              </div>
                              <span className="text-[12px] font-normal text-[#826D4F]">
                                {presetStorageLoading
                                  ? "载入中…"
                                  : presetStorageDirty
                                    ? "有未保存修改"
                                    : `${Object.keys(presetStorageEntries).length} 项键`}
                              </span>
                            </div>

                            {hasCatGodConfig && (
                              <div className="rounded-[8px] border border-[#D8C19A] bg-[#FFFDF8] p-3.5 space-y-2.5">
                                <div className="flex items-center justify-between gap-2">
                                  <span className="text-[13px] font-medium text-[#7A2A34]">
                                    ✦ 小猫之神预设快捷配置（CatGod_Oracle_State）
                                  </span>
                                  <span className="text-[12px] text-[#8A7557]">
                                    替代酒馆助手悬浮菜单，零 DOM 注入
                                  </span>
                                </div>
                                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3 text-[12.5px]">
                                  <div>
                                    <label className="mb-1 block text-[12.5px] font-medium text-[#6E5940]">
                                      运行模式
                                    </label>
                                    <Select
                                      tone={selectTone}
                                      size="sm"
                                      aria-label="运行模式"
                                      value={catGodState.mode ?? "theater"}
                                      onChange={(val) =>
                                        updateCatGodOracleState((prev) => ({
                                          ...prev,
                                          mode: val,
                                        }))
                                      }
                                      options={[
                                        { value: "theater", label: "剧场模式 (theater)" },
                                        { value: "chat", label: "轻聊模式 (chat)" },
                                      ]}
                                    />
                                  </div>
                                  <div className="flex items-center gap-2 pt-4">
                                    <GrimoireCheckbox
                                      checked={Boolean(catGodState.deepThink)}
                                      onChange={(checked) =>
                                        updateCatGodOracleState((prev) => ({
                                          ...prev,
                                          deepThink: checked,
                                        }))
                                      }
                                      ariaLabel="开启深度推演 deepThink"
                                    />
                                    <span className="text-[#3C2E20]">深度大思考 (deepThink)</span>
                                  </div>
                                  <div className="flex items-center gap-2 pt-4">
                                    <GrimoireCheckbox
                                      checked={catGodState.chat?.autoReturn !== false}
                                      onChange={(checked) =>
                                        updateCatGodOracleState((prev) => ({
                                          ...prev,
                                          chat: {
                                            ...(prev.chat && typeof prev.chat === "object"
                                              ? (prev.chat as Record<string, unknown>)
                                              : {}),
                                            autoReturn: checked,
                                          },
                                        }))
                                      }
                                      ariaLabel="轻聊自动回剧场"
                                    />
                                    <span className="text-[#3C2E20]">轻聊自动回剧场</span>
                                  </div>
                                </div>
                              </div>
                            )}

                            <div className="space-y-1.5">
                              <label className="block text-[12.5px] font-medium text-[#6D5A42]">
                                原始键值 JSON（与本预设一一绑定，存储在 <code className="font-mono text-[12px]">Data/Theater/preset_storage/</code>）
                              </label>
                              <textarea
                                rows={6}
                                value={presetStorageRawJson}
                                onChange={(e) => {
                                  setPresetStorageRawJson(e.target.value);
                                  setPresetStorageRawError(null);
                                  setPresetStorageDirty(true);
                                }}
                                className="grimoire-ledger-area w-full font-mono !text-[12px] leading-relaxed resize-y"
                              />
                              {presetStorageRawError && (
                                <div className="rounded border border-[#DFB5AE] bg-[#FAF0EE] px-2.5 py-1 text-[12px] text-[#9A3535]">
                                  {presetStorageRawError}
                                </div>
                              )}
                              <div className="flex items-center justify-end gap-2 pt-1">
                                <GrimoireButton
                                  variant="parchment"
                                  size="sm"
                                  disabled={busy || !presetDraft.id}
                                  onClick={() => void handleClearPresetStorage()}
                                >
                                  清空存储
                                </GrimoireButton>
                                <GrimoireButton
                                  variant="seal"
                                  size="sm"
                                  disabled={busy || !presetDraft.id}
                                  onClick={() => void handleSavePresetStorage()}
                                >
                                  保存扩展存储
                                </GrimoireButton>
                              </div>
                            </div>
                          </div>
                        </>
                      );
                    })()}
                  </div>
                ) : (
                  /* ── SUB-TAB 4: PRESET-LEVEL REGEX SCRIPTS ───────────────────── */
                  <div className="space-y-3">
                    <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#DECBA8] pb-2">
                      <div>
                        <span className="text-[13.5px] font-semibold tracking-[0.04em] text-[#3A2C1D]">
                          ※ 预设内置正则脚本
                        </span>
                        <span className="ml-2 text-[12px] text-[#8B7658]">
                          启用 {presetDraft.regexScripts.filter((r) => r.enabled).length}/
                          {presetDraft.regexScripts.length} 项 · 勾选或编辑后点底部「保存卷轴修改」生效
                        </span>
                      </div>
                      <input
                        type="search"
                        value={presetRegexSearch}
                        onChange={(e) => setPresetRegexSearch(e.target.value)}
                        placeholder="搜索正则名称或表达式…"
                        className={`${inputCls} !w-56 !py-1 text-[12.5px]`}
                      />
                    </div>

                    {presetDraft.regexScripts.length === 0 ? (
                      <div className="rounded-[10px] border border-dashed border-[#D8C7A8] bg-[#FBF6EA]/70 p-6 text-center text-[12.5px] text-[#7A6448]">
                        当前预设未绑定任何正则脚本。
                      </div>
                    ) : (() => {
                      const q = presetRegexSearch.trim().toLowerCase();
                      const indexed = presetDraft.regexScripts.map((rx, origIdx) => ({
                        rx,
                        origIdx,
                        rowKey: rx.id ? `${rx.id}__${origIdx}` : `rx_idx_${origIdx}`,
                      }));
                      const filtered = q
                        ? indexed.filter(
                            ({ rx }) =>
                              (rx.name ?? "").toLowerCase().includes(q) ||
                              (rx.findRegex ?? "").toLowerCase().includes(q),
                          )
                        : indexed;
                      if (filtered.length === 0) {
                        return (
                          <div className="rounded-[10px] border border-dashed border-[#D8C7A8] p-4 text-center text-[12.5px] text-[#8B7659]">
                            未找到匹配「{presetRegexSearch.trim()}」的预设正则
                          </div>
                        );
                      }
                      return (
                        <div className="space-y-2">
                          {filtered.map(({ rx, origIdx, rowKey }) => {
                            const expanded = expandedPresetRegexId === rowKey;
                            const depthLabel =
                              rx.minDepth != null || rx.maxDepth != null
                                ? `深度 ${rx.minDepth ?? 0}..${rx.maxDepth ?? "∞"}`
                                : null;
                            return (
                              <div
                                key={rowKey}
                                className={`rounded-[9px] border border-[#DFCEB0] bg-[#FFFDF8] transition-opacity ${
                                  rx.enabled ? "" : "opacity-65"
                                }`}
                              >
                                <div className="flex items-center gap-2.5 px-3 py-2.5">
                                  <GrimoireCheckbox
                                    checked={rx.enabled}
                                    onChange={(checked) =>
                                      updatePresetRegexScriptAt(origIdx, { enabled: checked })
                                    }
                                    ariaLabel={`启用或停用正则 ${rx.name || rx.id}`}
                                  />
                                  <button
                                    type="button"
                                    onClick={() =>
                                      setExpandedPresetRegexId(expanded ? null : rowKey)
                                    }
                                    className="min-w-0 flex-1 text-left cursor-pointer"
                                  >
                                    <div className="flex flex-wrap items-center gap-1.5">
                                      <span className="truncate text-[13px] font-medium text-[#2C2116]">
                                        {rx.name || rx.id || `正则 #${origIdx + 1}`}
                                      </span>
                                      {rx.markdownOnly && (
                                        <span className="rounded bg-[#F3E9D6] px-2 py-0.5 text-[11.5px] text-[#7A6347]">
                                          仅展示
                                        </span>
                                      )}
                                      {rx.promptOnly && (
                                        <span className="rounded bg-[#EEF1FA] px-2 py-0.5 text-[11.5px] text-[#38487E]">
                                          仅提示词
                                        </span>
                                      )}
                                      {depthLabel && (
                                        <span className="rounded bg-[#F8E9E4] px-2 py-0.5 font-mono text-[11.5px] text-[#862D3A]">
                                          {depthLabel}
                                        </span>
                                      )}
                                      {(rx.placement ?? []).map((pl) => (
                                        <span
                                          key={pl}
                                          className="rounded border border-[#E4D5B8] px-1.5 py-0.5 font-mono text-[11.5px] text-[#8B7658]"
                                        >
                                          {pl}
                                        </span>
                                      ))}
                                    </div>
                                    <div className="mt-1 truncate font-mono text-[12px] text-[#8B7658]">
                                      {rx.findRegex}
                                    </div>
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() =>
                                      setExpandedPresetRegexId(expanded ? null : rowKey)
                                    }
                                    className="shrink-0 text-[12px] text-[#6D5A42] hover:text-[#2C2116] cursor-pointer"
                                  >
                                    {expanded ? "收起 ▴" : "详情 ▾"}
                                  </button>
                                </div>

                                {expanded && (
                                  <div className="space-y-2.5 border-t border-[#EAE0CA] bg-[#FAF5EA]/70 px-3.5 py-3">
                                    <div>
                                      <label className="mb-0.5 block text-[12.5px] font-medium text-[#6D5A42]">
                                        匹配正则（Find Regex）
                                      </label>
                                      <input
                                        className={`${inputCls} font-mono !text-[12.5px]`}
                                        value={rx.findRegex}
                                        onChange={(e) =>
                                          updatePresetRegexScriptAt(origIdx, {
                                            findRegex: e.target.value,
                                          })
                                        }
                                      />
                                    </div>
                                    <div>
                                      <label className="mb-0.5 block text-[12.5px] font-medium text-[#6D5A42]">
                                        替换文本（Replace String，留空即删除匹配项）
                                      </label>
                                      <textarea
                                        rows={4}
                                        className="grimoire-ledger-area w-full font-mono !text-[12.5px] leading-relaxed resize-y"
                                        value={rx.replaceString}
                                        onChange={(e) =>
                                          updatePresetRegexScriptAt(origIdx, {
                                            replaceString: e.target.value,
                                          })
                                        }
                                      />
                                    </div>
                                    <div className="flex flex-wrap items-center gap-4 text-[12.5px] text-[#4C3B28]">
                                      <label className="inline-flex items-center gap-1 cursor-pointer">
                                        <input
                                          type="checkbox"
                                          className={checkCls}
                                          checked={rx.markdownOnly}
                                          onChange={(e) =>
                                            updatePresetRegexScriptAt(origIdx, {
                                              markdownOnly: e.target.checked,
                                            })
                                          }
                                        />
                                        仅影响展示（markdownOnly）
                                      </label>
                                      <label className="inline-flex items-center gap-1 cursor-pointer">
                                        <input
                                          type="checkbox"
                                          className={checkCls}
                                          checked={rx.promptOnly}
                                          onChange={(e) =>
                                            updatePresetRegexScriptAt(origIdx, {
                                              promptOnly: e.target.checked,
                                            })
                                          }
                                        />
                                        仅影响提示词（promptOnly）
                                      </label>
                                      <div className="flex items-center gap-1.5">
                                        <span className="text-[12px] text-[#7A664C]">minDepth</span>
                                        <input
                                          type="number"
                                          min="0"
                                          placeholder="无"
                                          className={`${inputCls} !w-16 !py-0.5 font-mono text-[12px]`}
                                          value={rx.minDepth ?? ""}
                                          onChange={(e) =>
                                            updatePresetRegexScriptAt(origIdx, {
                                              minDepth: parseOptionalInt(e.target.value),
                                            })
                                          }
                                        />
                                        <span className="text-[12px] text-[#7A664C]">maxDepth</span>
                                        <input
                                          type="number"
                                          min="0"
                                          placeholder="无"
                                          className={`${inputCls} !w-16 !py-0.5 font-mono text-[12px]`}
                                          value={rx.maxDepth ?? ""}
                                          onChange={(e) =>
                                            updatePresetRegexScriptAt(origIdx, {
                                              maxDepth: parseOptionalInt(e.target.value),
                                            })
                                          }
                                        />
                                      </div>
                                    </div>
                                  </div>
                                )}
                              </div>
                            );
                          })}
                        </div>
                      );
                    })()}
                  </div>
                )}
              </div>

              {/* Sticky preset action bar */}
              <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#DECBA8] bg-[#F4E9D6]/85 px-4 py-2.5">
                <div className="flex flex-wrap items-center gap-2">
                  <GrimoireButton
                    variant="parchment"
                    size="sm"
                    onClick={() => void handleSetGlobalPreset(presetDraft.id)}
                    disabled={busy || !presetDraft.id || presetDraft.id === activePresetId}
                  >
                    设为全局默认
                  </GrimoireButton>
                  {activeCard && presetDraft.id && (() => {
                    const isBoundToCurrentCard = cardPresetPrefs[activeCard.id] === presetDraft.id;
                    return (
                      <GrimoireButton
                        variant={isBoundToCurrentCard ? "seal" : "parchment"}
                        size="sm"
                        onClick={() =>
                          void handleSetCardBoundPreset(
                            activeCard.id,
                            isBoundToCurrentCard ? null : presetDraft.id,
                            activeCard.name,
                          )
                        }
                        disabled={busy}
                        title={
                          isBoundToCurrentCard
                            ? `取消「${activeCard.name}」的专属预设绑定`
                            : `将此预设绑定给「${activeCard.name}」（以后新开篇章自动应用）`
                        }
                      >
                        {isBoundToCurrentCard ? "🔗 取消绑卡" : "🔗 绑至当前卡"}
                      </GrimoireButton>
                    );
                  })()}
                  {activeSession && (
                    <GrimoireButton
                      variant="parchment"
                      size="sm"
                      onClick={() => void handleBindSessionPreset(presetDraft.id)}
                      disabled={busy || !presetDraft.id || activeSession.presetId === presetDraft.id}
                    >
                      应用于当前篇章
                    </GrimoireButton>
                  )}
                  {activeSession?.presetId && (
                    <GrimoireButton
                      variant="parchment"
                      size="sm"
                      onClick={() => void handleUnpinSessionPreset()}
                      disabled={busy}
                      title="取消当前篇章的预设锁定，改为自动跟随全局默认预设"
                    >
                      跟随全局默认
                    </GrimoireButton>
                  )}
                  <GrimoireButton
                    variant="parchment"
                    size="sm"
                    onClick={() => void handleExportPresetJson(presetDraft.id, presetDraft.name)}
                    disabled={busy || !presetDraft.id}
                    title="导出为 SillyTavern OpenAI/CC 兼容预设 JSON 文件"
                  >
                    导出预设 JSON
                  </GrimoireButton>
                  {!presetDraft.builtin && (
                    <GrimoireButton
                      variant="danger"
                      size="sm"
                      onClick={() => handleDeletePreset(presetDraft.id)}
                      disabled={busy}
                    >
                      删除预设
                    </GrimoireButton>
                  )}
                </div>
                <div className="flex items-center gap-2">
                  {presetDirty && savedSelectedPreset && (
                    <>
                      <span className="rounded-full border border-[#C67B5C]/55 bg-[#FBF0EA] px-2 py-0.5 text-[12px] font-medium text-[#8C3726]">
                        未保存
                      </span>
                      <GrimoireButton
                        variant="parchment"
                        size="sm"
                        disabled={busy}
                        onClick={() => {
                          const savedJson = JSON.stringify(savedSelectedPreset);
                          lastLoadedPresetRef.current = {
                            id: savedSelectedPreset.id,
                            json: savedJson,
                          };
                          setPresetDraft(JSON.parse(savedJson));
                          showFlash("已放弃未保存修改");
                        }}
                      >
                        放弃修改
                      </GrimoireButton>
                    </>
                  )}
                  <GrimoireButton
                    variant="seal"
                    size="md"
                    onClick={handleSavePreset}
                    disabled={busy || isSelectedPresetHydrating}
                  >
                    {isSelectedPresetHydrating
                      ? "正在加载预设详情…"
                      : presetDirty
                        ? "保存卷轴修改 *"
                        : "保存卷轴修改"}
                  </GrimoireButton>
                </div>
              </div>
            </div>
          ) : (
            <div className={`${cardBg} flex items-center justify-center p-6 text-[13px] text-[#7D6A50]`}>
              请选择或导入一份叙事预设
            </div>
          )}
        </div>
      )}

      {/* ── SECTION 2: WORLDBOOKS (LOREBOOK) ───────────────────────────── */}
      {section === "worldbooks" && (
        <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-y-auto p-3.5 md:overflow-hidden md:grid-cols-[268px_minmax(0,1fr)]">
          {/* Left worldbook shelf */}
          <div className={`${cardBg} flex min-h-0 flex-col p-2.5`}>
            <div className="mb-2 flex items-center gap-2">
              <GrimoireButton
                variant="parchment"
                size="sm"
                onClick={handleCreateWorldbook}
                disabled={busy}
                className="flex-1"
              >
                + 新建
              </GrimoireButton>
              <GrimoireButton
                variant="seal"
                size="sm"
                onClick={() => wbImportRef.current?.click()}
                disabled={busy}
                className="flex-1"
              >
                导入 JSON
              </GrimoireButton>
            </div>

            <div className="mb-2">
              <input
                type="search"
                value={wbFilterQuery}
                onChange={(e) => setWbFilterQuery(e.target.value)}
                placeholder="筛选世界书名称或专用标记…"
                aria-label="筛选世界书"
                className={`${inputCls} !py-1.5 text-[12.5px]`}
              />
            </div>

            <div className="mb-2 flex flex-wrap gap-1.5">
              {(
                [
                  ["all", "全部"],
                  ["card_bound", "🔗 绑卡"],
                  ["general", "通用"],
                  ["model_patch", "模型补丁"],
                  ["gvu_plugin", "GVU插件"],
                ] as const
              ).map(([key, label]) => (
                <button
                  key={key}
                  type="button"
                  onClick={() => setWbCategoryFilter(key)}
                  className={`rounded-full border px-2 py-0.5 text-[11.5px] transition-colors cursor-pointer ${
                    wbCategoryFilter === key
                      ? "border-[#9E3B49]/55 bg-[#F8E9E4] font-medium text-[#862D3A]"
                      : "border-[#DFCFAF] bg-[#FBF6EA]/70 text-[#7A6347] hover:border-[#C5A265]"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>

            <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto pr-0.5">
              {activeCard &&
                (wbCategoryFilter === "all" || wbCategoryFilter === "card_bound") &&
                (!wbFilterQuery.trim() ||
                  `${activeCard.name} 内嵌世界书 随卡内置`
                    .toLowerCase()
                    .includes(wbFilterQuery.trim().toLowerCase())) && (() => {
                  const embeddedPill = buildScopePillDescriptor("embedded");
                  return (
                    <button
                      type="button"
                      onClick={() => setSelectedWbKey(`card:${activeCard.id}`)}
                      className={`w-full rounded-[8px] border px-2.5 py-2 text-left transition-colors cursor-pointer ${
                        selectedWbKey === `card:${activeCard.id}`
                          ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                          : "border-[#38487E]/30 bg-[#F7F9FD] hover:border-[#38487E]/55"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-1.5">
                        <span className="truncate text-[13px] font-medium text-[#2C2116]">
                          {activeCard.name}
                        </span>
                        <span className="shrink-0 text-[12px] text-[#836F54]">
                          {activeCard.isSummary
                            ? (activeCard.lorebookCount ?? activeCard.lorebook.length)
                            : activeCard.lorebook.length}{" "}
                          条
                        </span>
                      </div>
                      <div className="mt-1.5 flex flex-wrap items-center justify-between gap-1">
                        <span
                          title={embeddedPill.title}
                          className={`rounded-full border px-2 py-0.5 text-[11.5px] font-medium ${assetBadgeToneClass(
                            embeddedPill.tone,
                          )}`}
                        >
                          {embeddedPill.label}
                        </span>
                        <span className="text-[11.5px] text-[#6E5C49]">随角色卡自动激活</span>
                      </div>
                    </button>
                  );
                })()}

              {(() => {
                const q = wbFilterQuery.trim().toLowerCase();
                const wbBindingCtx = { cards, cardWorldbookPrefs, sessions };
                const visibleWbs = worldbooks.filter((wb) => {
                  const wbCls = classifyTheaterWorldbook(wb, globalRegexScripts, wbBindingCtx);
                  if (wbCategoryFilter === "general" && (wbCls.isDedicated || wbCls.isCardBound)) {
                    return false;
                  }
                  if (wbCategoryFilter === "card_bound") {
                    if (!wbCls.isCardBound && wbCls.category !== "card_bound") return false;
                  } else if (
                    wbCategoryFilter !== "all" &&
                    wbCategoryFilter !== "general" &&
                    wbCls.category !== wbCategoryFilter
                  ) {
                    return false;
                  }
                  if (!q) return true;
                  const hay = [
                    wb.name,
                    wbCls.effectiveScopeTag,
                    ...wbCls.cardBinding.boundCards.map((c) => c.name),
                    ...wbCls.badges.map((b) => b.label),
                  ]
                    .join(" ")
                    .toLowerCase();
                  return hay.includes(q);
                });
                if (visibleWbs.length === 0 && (wbCategoryFilter !== "all" || (q && !activeCard?.name.toLowerCase().includes(q)))) {
                  return (
                    <div className="rounded-[8px] border border-dashed border-[#D8C7A8] p-3 text-center text-[12.5px] text-[#8B7659]">
                      当前筛选条件下无匹配世界书
                    </div>
                  );
                }
                return visibleWbs.map((wb) => {
                  const selected = selectedWbKey === wb.id;
                  const mounted = Boolean(activeSession?.worldbookIds?.includes(wb.id));
                  const isLinkedToActiveCard = worldbookMatchesCardLinks(wb, activeCard);
                  const wbCls = classifyTheaterWorldbook(wb, globalRegexScripts, wbBindingCtx);
                  return (
                    <div
                      key={wb.id}
                      role="button"
                      tabIndex={0}
                      onClick={() => setSelectedWbKey(wb.id)}
                      onKeyDown={(e) => {
                        if (e.target !== e.currentTarget) return;
                        if (e.key === "Enter" || e.key === " ") {
                          e.preventDefault();
                          setSelectedWbKey(wb.id);
                        }
                      }}
                      className={`rounded-[8px] border px-2.5 py-2 transition-colors cursor-pointer ${
                        selected
                          ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                          : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                      }`}
                    >
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          setSelectedWbKey(wb.id);
                        }}
                        className="w-full text-left cursor-pointer"
                      >
                        <div className="flex items-center justify-between gap-1.5">
                          <span className="truncate text-[13px] font-medium text-[#2C2116]">
                            {wb.name}
                          </span>
                          <span className="shrink-0 text-[12px] text-[#8A7557]">
                            {wb.entryCount ?? wb.entries.length} 条
                          </span>
                        </div>
                      </button>
                      {wbCls.badges.length > 0 && (
                        <div className="mt-1.5 flex flex-wrap items-center gap-1">
                          {wbCls.badges.map((badge, idx) => (
                            <span
                              key={`${wb.id}_b_${idx}`}
                              title={badge.title}
                              className={`rounded-full border px-2 py-0.5 text-[11.5px] ${assetBadgeToneClass(
                                badge.tone,
                              )}`}
                            >
                              {badge.label}
                            </span>
                          ))}
                        </div>
                      )}
                      <div className="mt-1.5 flex flex-wrap items-center justify-between gap-1.5 text-[12px]">
                        <div className="flex flex-wrap items-center gap-1">
                          {wb.enabledGlobally && (
                            <span
                              className={`rounded-full border px-2 py-0.5 text-[11.5px] font-medium ${assetBadgeToneClass(
                                "emerald",
                              )}`}
                            >
                              ★ 全局常驻
                            </span>
                          )}
                          {isLinkedToActiveCard && (
                            <span
                              title={`「${activeCard?.name}」卡内声明外挂，自动激活`}
                              className={`rounded-full border px-2 py-0.5 text-[11.5px] font-medium ${assetBadgeToneClass(
                                "crimson",
                              )}`}
                            >
                              🔗 随当前卡生效
                            </span>
                          )}
                          {wb.useSemantic && (
                            <span className="rounded bg-[#EEE4D1] px-2 py-0.5 text-[11.5px] text-[#665239]">
                              语义召回
                            </span>
                          )}
                        </div>
                        {activeSession && !wb.enabledGlobally && !isLinkedToActiveCard && (
                          <label
                            onClick={(e) => e.stopPropagation()}
                            className="inline-flex cursor-pointer items-center gap-1 text-[#7D2F2F]"
                          >
                            <input
                              type="checkbox"
                              className={checkCls}
                              checked={mounted}
                              onClick={(e) => e.stopPropagation()}
                              onChange={() => void handleToggleSessionWorldbook(wb.id)}
                            />
                            {mounted ? "📌 已挂载" : "本场挂载"}
                          </label>
                        )}
                      </div>
                    </div>
                  );
                });
              })()}

              {worldbooks.length === 0 && !activeCard && (
                <div className="rounded-[8px] border border-dashed border-[#D8C7A8] p-3 text-center text-[12.5px] text-[#8B7659]">
                  尚未添加独立世界书，可点击上方新建或导入 SillyTavern JSON。
                </div>
              )}
            </div>
          </div>

          {/* Right worldbook + entries editor */}
          {wbDraft || isEditingCardLore ? (
            <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden`}>
              {isSelectedWbHydrating && (
                <div className="border-b border-[#D8C194] bg-[#FBF4E4] px-4 py-2 text-[12.5px] text-[#7D5B2B]">
                  正在按需加载世界书完整词条内容，加载完成后即可编辑与保存……
                </div>
              )}
              {/* Worldbook top config bar */}
              <div className="space-y-2 border-b border-[#E4D5B8] bg-[#F7EFE0]/70 p-3">
                {wbDraft ? (
                  <div className="space-y-2">
                    <div className="flex flex-wrap items-center gap-2">
                      <input
                        className={`${inputCls} max-w-[240px] font-medium`}
                        value={wbDraft.name}
                        onChange={(e) => setWbDraft({ ...wbDraft, name: e.target.value })}
                        placeholder="世界书名称"
                      />
                      <label className="inline-flex cursor-pointer items-center gap-1.5 text-[12.5px] text-[#4C3B28]">
                        <input
                          type="checkbox"
                          className={checkCls}
                          checked={wbDraft.enabledGlobally}
                          onChange={(e) =>
                            setWbDraft({ ...wbDraft, enabledGlobally: e.target.checked })
                          }
                        />
                        全局常驻激活
                      </label>
                      <label
                        className="inline-flex cursor-pointer items-center gap-1.5 text-[12.5px] text-[#4C3B28]"
                        title="默认关闭（推荐关键词/正则确定性匹配）。开启后使用本地 E5 语义召回，Rust 引擎有效相似度下限为 0.80。"
                      >
                        <input
                          type="checkbox"
                          className={checkCls}
                          checked={wbDraft.useSemantic}
                          onChange={(e) =>
                            setWbDraft({ ...wbDraft, useSemantic: e.target.checked })
                          }
                        />
                        启用本地 E5 语义召回（阈值 ≥ 0.80）
                      </label>
                      <div className="ml-auto flex items-center gap-1.5">
                        <button
                          type="button"
                          onClick={() => void handleExportWorldbook(wbDraft.id, wbDraft.name)}
                          className={btnInk}
                        >
                          导出 JSON
                        </button>
                        <button
                          type="button"
                          onClick={() => void handleDeleteWorldbook(wbDraft.id)}
                          disabled={busy}
                          className="rounded-[7px] border border-[#DFB5AE] bg-[#FAF0EE] px-2.5 py-1.5 text-[12.5px] text-[#9A3535] hover:bg-[#F5E0DC] cursor-pointer"
                        >
                          删除
                        </button>
                      </div>
                    </div>

                    {(() => {
                      const draftWbCls = classifyTheaterWorldbook(wbDraft, globalRegexScripts, {
                        cards,
                        cardWorldbookPrefs,
                        sessions,
                      });
                      const linkedTotal = draftWbCls.linkedGlobalRegexIds.length;
                      const linkedEnabled = draftWbCls.linkedGlobalRegexEnabledCount;
                      const boundCards = draftWbCls.cardBinding.boundCards;
                      return (
                        <>
                          {boundCards.length > 0 && (
                            <div className="flex flex-wrap items-center gap-1.5 rounded-[8px] border border-[#9E3B49]/28 bg-[#F8E9E4]/55 px-2.5 py-1.5 text-[12px]">
                              <span className="font-medium text-[#7D2B36]">
                                🔗 已绑定角色卡 ({boundCards.length})：
                              </span>
                              {boundCards.map((bc) => (
                                <span
                                  key={`${bc.id}_${bc.source}`}
                                  title={
                                    bc.source === "declared"
                                      ? "由角色卡 PNG/CHARX 内声明自动外挂"
                                      : bc.source === "pref"
                                        ? "已记为该角色卡的常挂世界书（新开篇章自动挂载）"
                                        : "已在当前角色卡的篇章中挂载"
                                  }
                                  className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[11.5px] ${
                                    bc.source === "declared"
                                      ? assetBadgeToneClass("crimson")
                                      : bc.source === "pref"
                                        ? assetBadgeToneClass("indigo")
                                        : assetBadgeToneClass("amber")
                                  }`}
                                >
                                  <span>{bc.name}</span>
                                  <span className="text-[11.5px] opacity-75">
                                    {bc.source === "declared"
                                      ? "卡内声明"
                                      : bc.source === "pref"
                                        ? "卡绑记忆"
                                        : "篇章挂载"}
                                  </span>
                                </span>
                              ))}
                            </div>
                          )}
                          <div className="flex flex-wrap items-center gap-1.5">
                            <span className="text-[12.5px] font-medium text-[#6D5A42]">
                              专用标记：
                            </span>
                            <input
                              className={`${inputCls} !max-w-[210px] !py-1 text-[12.5px]`}
                              placeholder={
                                draftWbCls.effectiveScopeTag
                                  ? `留空自动识别：${draftWbCls.effectiveScopeTag}`
                                  : "如：专卡配套 / 模型专用补丁"
                              }
                              value={wbDraft.scopeTag ?? ""}
                              onChange={(e) =>
                                setWbDraft({ ...wbDraft, scopeTag: e.target.value })
                              }
                            />
                            {WORLDBOOK_SCOPE_QUICK_OPTIONS.map((opt) => {
                              const active = (wbDraft.scopeTag ?? "").trim() === opt;
                              return (
                                <button
                                  key={opt}
                                  type="button"
                                  onClick={() =>
                                    setWbDraft({
                                      ...wbDraft,
                                      scopeTag: active ? "" : opt,
                                    })
                                  }
                                  className={`rounded-full border px-2.5 py-0.5 text-[12px] transition-colors cursor-pointer ${
                                    active
                                      ? "border-[#9E3B49]/55 bg-[#F8E9E4] font-medium text-[#862D3A]"
                                      : "border-[#DFCFAF] bg-[#FFFDF8] text-[#6E593F] hover:border-[#C5A265]"
                                  }`}
                                >
                                  {opt}
                                </button>
                              );
                            })}
                          </div>

                          {linkedTotal > 0 && (
                            <div className="flex flex-wrap items-center justify-between gap-2 rounded-[8px] border border-[#9E3B49]/35 bg-[#F8E9E4]/75 px-3 py-2 text-[12px] text-[#7D2B36]">
                              <span>
                                ✦ 检测到 GVU 系统包
                                {draftWbCls.gvuNamespace ? `（${draftWbCls.gvuNamespace}）` : ""}
                                ：已关联 <strong>{linkedTotal}</strong> 条全局正则，当前启用{" "}
                                <strong>
                                  {linkedEnabled}/{linkedTotal}
                                </strong>{" "}
                                条
                                {linkedEnabled < linkedTotal ? "（需启用配套正则才可解析变量标签）" : ""}
                              </span>
                              <div className="flex items-center gap-1.5">
                                {linkedEnabled < linkedTotal ? (
                                  <button
                                    type="button"
                                    disabled={busy}
                                    onClick={() =>
                                      void handleToggleLinkedGvuRegexes(
                                        draftWbCls.linkedGlobalRegexIds,
                                        true,
                                      )
                                    }
                                    className="rounded border border-[#9E3B49]/50 bg-[#8E3535] px-2.5 py-0.5 text-[12px] font-medium text-[#FFFDF8] hover:bg-[#772A2A] cursor-pointer"
                                  >
                                    一键启用全部配套正则
                                  </button>
                                ) : (
                                  <button
                                    type="button"
                                    disabled={busy}
                                    onClick={() =>
                                      void handleToggleLinkedGvuRegexes(
                                        draftWbCls.linkedGlobalRegexIds,
                                        false,
                                      )
                                    }
                                    className="rounded border border-[#C5A265]/55 bg-[#FFFDF8] px-2.5 py-0.5 text-[12px] text-[#6D563B] hover:bg-[#F5EBD7] cursor-pointer"
                                  >
                                    一键停用配套正则
                                  </button>
                                )}
                                <button
                                  type="button"
                                  onClick={() => {
                                    setRegexScope("global");
                                    setSection("regex");
                                  }}
                                  className="rounded border border-[#C5A265]/45 bg-[#FFFDF8] px-2.5 py-0.5 text-[12px] text-[#6D563B] hover:bg-[#F5EBD7] cursor-pointer"
                                >
                                  去正则页查看
                                </button>
                              </div>
                            </div>
                          )}
                        </>
                      );
                    })()}
                  </div>
                ) : (
                  <div className="text-[13px] font-medium text-[#3A2C1D]">
                    {activeCard?.name} · 卡片内嵌世界书（编辑后直接写回该角色卡）
                  </div>
                )}

                {/* Live Trigger Test Bar */}
                <div className="flex items-center gap-1.5">
                  <input
                    className={inputCls}
                    placeholder="输入一句测试台词，实时检测哪些世界书词条会被触发……"
                    value={wbTestInput}
                    onChange={(e) => setWbTestInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void handleTestWorldbook();
                    }}
                  />
                  <button
                    type="button"
                    onClick={() => void handleTestWorldbook()}
                    disabled={busy || !wbTestInput.trim()}
                    className={`${btnInk} shrink-0`}
                  >
                    测试触发
                  </button>
                </div>
                {wbTestHits && (
                  <div className="flex flex-wrap items-center gap-1.5 text-[12px]">
                    <span className="text-[#786348]">命中 {wbTestHits.length} 条：</span>
                    {wbTestHits.length === 0 ? (
                      <span className="text-[#9A8568]">无词条触发</span>
                    ) : (
                      wbTestHits.map((h) => (
                        <span
                          key={`${h.entryId}_${h.reason}`}
                          className="rounded border border-[#D4BD95] bg-[#FFFDF8] px-2 py-0.5 text-[#5A3428]"
                        >
                          {h.entryName} · {h.reason} · {POS_LABEL[h.position] ?? h.position}
                          {h.position === "at_depth"
                            ? `(${h.depth})`
                            : h.position === "outlet" && h.outletName?.trim()
                              ? `(${h.outletName.trim()})`
                              : ""}
                        </span>
                      ))
                    )}
                  </div>
                )}
              </div>

              {/* Dual-pane entries list + entry editor */}
              <div className="grid min-h-0 flex-1 grid-cols-1 overflow-hidden lg:grid-cols-[236px_minmax(0,1fr)]">
                <div className="flex min-h-0 flex-col border-b border-[#E5D7BC] p-2.5 lg:border-b-0 lg:border-r">
                  <button type="button" onClick={addLoreEntry} className={`${btnInk} mb-2 w-full`}>
                    + 新增词条
                  </button>
                  <div className="min-h-0 flex-1 space-y-1 overflow-y-auto pr-0.5">
                    {currentEntries.map((e) => {
                      const sel = e.id === selectedEntryId;
                      const firstLine = e.content
                        .split(/\r?\n/)
                        .map((l) => l.trim())
                        .find(Boolean) ?? "";
                      const displayTitle =
                        e.name && !/^lore_\d+$/.test(e.name.trim())
                          ? e.name
                          : e.keys[0] || firstLine || e.id;
                      const subline =
                        e.keys.length > 0
                          ? e.keys.join(", ")
                          : firstLine && firstLine !== displayTitle
                            ? firstLine
                            : `${e.content.length} 字`;
                      return (
                        <button
                          key={e.id}
                          type="button"
                          onClick={() => setSelectedEntryId(e.id)}
                          className={`w-full rounded-[7px] border px-2.5 py-2 text-left text-[12.5px] transition-colors cursor-pointer ${
                            sel
                              ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                              : "border-[#E8DAC0] bg-[#FFFDF8] hover:border-[#C5AE86]"
                          } ${e.enabled === false ? "opacity-55" : ""}`}
                        >
                          <div className="flex items-center justify-between gap-1.5">
                            <span className="truncate font-medium text-[#2E2317]">
                              {displayTitle}
                            </span>
                            {e.constant && (
                              <span className="shrink-0 rounded bg-[#E6ECF6] px-1.5 py-0.5 text-[11.5px] text-[#334A78]">
                                常驻
                              </span>
                            )}
                          </div>
                          <div className="mt-0.5 truncate text-[12px] text-[#8B7658]">
                            {subline}
                          </div>
                        </button>
                      );
                    })}
                    {currentEntries.length === 0 && (
                      <div className="p-3 text-center text-[12.5px] text-[#8E795C]">
                        暂无词条，点击上方新增。
                      </div>
                    )}
                  </div>
                </div>

                {/* Selected Entry Editor — flex-1 fills full vertical height */}
                <div className="flex min-h-0 flex-col overflow-hidden p-3">
                  {activeEntry ? (
                    <div className="flex min-h-0 flex-1 flex-col gap-2.5">
                      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
                        <input
                          className={`${inputCls} max-w-[260px] font-medium`}
                          value={activeEntry.name ?? ""}
                          placeholder="词条标题 / 备注"
                          onChange={(e) => updateActiveEntry({ name: e.target.value })}
                        />
                        <div className="flex flex-wrap items-center gap-2.5 text-[12.5px] text-[#513F2B]">
                          <label className="inline-flex cursor-pointer items-center gap-1">
                            <input
                              type="checkbox"
                              className={checkCls}
                              checked={activeEntry.enabled !== false}
                              onChange={(e) => updateActiveEntry({ enabled: e.target.checked })}
                            />
                            启用
                          </label>
                          <label className="inline-flex cursor-pointer items-center gap-1">
                            <input
                              type="checkbox"
                              className={checkCls}
                              checked={Boolean(activeEntry.constant)}
                              onChange={(e) => updateActiveEntry({ constant: e.target.checked })}
                            />
                            常驻蓝灯
                          </label>
                          <label className="inline-flex cursor-pointer items-center gap-1">
                            <input
                              type="checkbox"
                              className={checkCls}
                              checked={Boolean(activeEntry.selective)}
                              onChange={(e) => updateActiveEntry({ selective: e.target.checked })}
                            />
                            次级词过滤
                          </label>
                          <label className="inline-flex cursor-pointer items-center gap-1">
                            <input
                              type="checkbox"
                              className={checkCls}
                              checked={Boolean(activeEntry.useRegex)}
                              onChange={(e) => updateActiveEntry({ useRegex: e.target.checked })}
                            />
                            正则键
                          </label>
                          <label className="inline-flex cursor-pointer items-center gap-1">
                            <input
                              type="checkbox"
                              className={checkCls}
                              checked={Boolean(activeEntry.preventRecursion)}
                              onChange={(e) =>
                                updateActiveEntry({ preventRecursion: e.target.checked })
                              }
                            />
                            禁止递归
                          </label>
                          <button
                            type="button"
                            onClick={() => deleteLoreEntry(activeEntry.id)}
                            className="text-[12.5px] text-[#9A3535] hover:underline cursor-pointer"
                          >
                            删除词条
                          </button>
                        </div>
                      </div>

                      <div className="grid shrink-0 grid-cols-1 gap-2 sm:grid-cols-2">
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">
                            主触发关键词（逗号分隔，支持 /regex/i）
                          </label>
                          <input
                            className={inputCls}
                            value={(activeEntry.keys ?? []).join(", ")}
                            onChange={(e) =>
                              updateActiveEntry({
                                keys: e.target.value
                                  .split(/[,，]/)
                                  .map((s) => s.trim())
                                  .filter(Boolean),
                              })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">
                            次级关键词（勾选「次级词过滤」时需同时命中）
                          </label>
                          <input
                            className={inputCls}
                            value={(activeEntry.secondaryKeys ?? []).join(", ")}
                            onChange={(e) =>
                              updateActiveEntry({
                                secondaryKeys: e.target.value
                                  .split(/[,，]/)
                                  .map((s) => s.trim())
                                  .filter(Boolean),
                              })
                            }
                          />
                        </div>
                      </div>

                      <div className="grid shrink-0 grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-6">
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">注入位置</label>
                          <Select
                            tone={selectTone}
                            size="sm"
                            aria-label="词条注入位置"
                            value={activeEntry.position ?? "after_char"}
                            onChange={(val) =>
                              updateActiveEntry({
                                position: val as TheaterLorebookPosition,
                              })
                            }
                            options={THEATER_LOREBOOK_POSITION_OPTIONS}
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">深度 @D</label>
                          <input
                            type="number"
                            min="0"
                            max="32"
                            className={inputCls}
                            disabled={(activeEntry.position ?? "after_char") !== "at_depth"}
                            value={activeEntry.depth ?? 4}
                            onChange={(e) =>
                              updateActiveEntry({ depth: Math.max(0, Number(e.target.value) || 0) })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">插入顺序 Order</label>
                          <input
                            type="number"
                            className={inputCls}
                            value={activeEntry.order ?? 100}
                            onChange={(e) =>
                              updateActiveEntry({ order: Number(e.target.value) || 100 })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">预算优先级</label>
                          <input
                            type="number"
                            className={inputCls}
                            value={activeEntry.priority ?? 10}
                            onChange={(e) =>
                              updateActiveEntry({ priority: Number(e.target.value) || 10 })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">扫描轮深</label>
                          <input
                            type="number"
                            min="0"
                            placeholder="默认"
                            className={inputCls}
                            value={activeEntry.scanDepth ?? ""}
                            onChange={(e) =>
                              updateActiveEntry({
                                scanDepth: e.target.value === "" ? null : Number(e.target.value),
                              })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">递归延迟</label>
                          <input
                            type="number"
                            min={0}
                            max={10}
                            aria-label="递归延迟层级"
                            placeholder="0 (不延迟)"
                            className={inputCls}
                            value={activeEntry.delayUntilRecursion ?? ""}
                            onChange={(e) => {
                              const raw = e.target.value.trim();
                              if (!raw) {
                                updateActiveEntry({ delayUntilRecursion: null });
                                return;
                              }
                              const n = Math.min(10, Math.max(0, Math.floor(Number(raw) || 0)));
                              updateActiveEntry({ delayUntilRecursion: n > 0 ? n : null });
                            }}
                          />
                        </div>
                      </div>

                      {(activeEntry.position ?? "after_char") === "outlet" && (
                        <div className="shrink-0">
                          <label className="text-[12.5px] font-medium text-[#7A664C]">
                            Outlet 名称（供模板 {"{{outlet::名称}}"} 占位引用）
                          </label>
                          <input
                            aria-label="Outlet 出口名称"
                            className={inputCls}
                            placeholder="如：status_slot"
                            value={activeEntry.outletName ?? ""}
                            onChange={(e) => {
                              const val = e.target.value;
                              updateActiveEntry({
                                outletName: val.trim() ? val : undefined,
                              });
                            }}
                          />
                        </div>
                      )}

                      <div className="flex min-h-0 flex-1 flex-col">
                        <div className="mb-1 flex items-center justify-between gap-2 text-[12px] text-[#7A664C]">
                          <label className="font-medium">
                            词条正文（支持 {"{{char}}"} / {"{{user}}"} / {"{{getvar::k}}"}）
                          </label>
                          <div className="flex items-center gap-2 shrink-0">
                            <span>{activeEntry.content.length} 字</span>
                            <button
                              type="button"
                              onClick={() => setProseMonoMode((v) => !v)}
                              title={proseMonoMode ? "切换为正文无衬线字体" : "切换为等宽字体（适合查看 EJS/模板语法）"}
                              className={`rounded border px-2 py-0.5 text-[12px] transition-colors cursor-pointer ${
                                proseMonoMode
                                  ? isDarkCodex
                                    ? "border-[#D8B986]/55 bg-[#D8B986]/16 text-[#F3DFB8]"
                                    : "border-[#8E3535]/55 bg-[#F5E1DC] text-[#7D2828]"
                                  : isDarkCodex
                                    ? "border-white/15 bg-white/5 text-[#9CA3AF] hover:text-[#E5E7EB]"
                                    : "border-[#D6C3A0] bg-[#FAF4E8] text-[#6E5C45] hover:text-[#3A2C1D]"
                              }`}
                            >
                              {proseMonoMode ? "等宽" : "正文"}
                            </button>
                          </div>
                        </div>
                        <textarea
                          ref={wbTextareaRef}
                          className={`${proseTextareaCls} min-h-[180px] flex-1 resize-none`}
                          value={activeEntry.content}
                          onScroll={(e) => {
                            if (activeWbEntryScrollKey) {
                              wbScrollMapRef.current.set(
                                activeWbEntryScrollKey,
                                e.currentTarget.scrollTop,
                              );
                            }
                          }}
                          onChange={(e) => updateActiveEntry({ content: e.target.value })}
                          placeholder="输入该世界书词条注入给模型的设定内容……"
                        />
                      </div>
                    </div>
                  ) : (
                    <div className="flex h-full items-center justify-center text-[12.5px] text-[#8B7659]">
                      在左侧选择或新增一条词条进行编辑
                    </div>
                  )}
                </div>
              </div>

              <div className="flex items-center justify-end border-t border-[#DECBA8] bg-[#F4E9D6]/85 px-4 py-2.5">
                <GrimoireButton
                  variant="seal"
                  size="md"
                  onClick={() => void handleSaveWorldbook()}
                  disabled={busy || isSelectedWbHydrating}
                >
                  {isSelectedWbHydrating ? "正在加载典籍词条…" : "保存典籍修改"}
                </GrimoireButton>
              </div>
            </div>
          ) : (
            <div className={`${cardBg} flex items-center justify-center p-6 text-[13px] text-[#7D6A50]`}>
              请新建或导入一本世界书
            </div>
          )}
        </div>
      )}

      {/* ── SECTION 3: REGEX SCRIPTS ───────────────────────────────────── */}
      {section === "regex" && (
        <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-y-auto p-3.5 md:overflow-hidden md:grid-cols-[268px_minmax(0,1fr)]">
          <div className={`${cardBg} flex min-h-0 flex-col p-2.5`}>
            <div className="mb-2 flex rounded-[7px] border border-[#DFCEAE] bg-[#F5ECDB] p-0.5 text-[12.5px]">
              <button
                type="button"
                onClick={() => {
                  setRegexScope("global");
                  setEditingRegex(null);
                }}
                className={`flex-1 rounded-[5px] py-1 cursor-pointer ${
                  regexScope === "global"
                    ? "bg-[#FFFDF8] font-medium text-[#7F2A2A]"
                    : "text-[#6D5A42]"
                }`}
              >
                全局 ({globalRegexScripts.length})
              </button>
              {presets.length > 0 && (
                <button
                  type="button"
                  onClick={() => {
                    setRegexScope("preset");
                    setEditingRegex(null);
                  }}
                  className={`flex-1 rounded-[5px] py-1 cursor-pointer ${
                    regexScope === "preset"
                      ? "bg-[#FFFDF8] font-medium text-[#7F2A2A]"
                      : "text-[#6D5A42]"
                  }`}
                >
                  预设正则 (
                  {effectiveRegexPreset
                    ? effectiveRegexPreset.slim
                      ? (effectiveRegexPreset.regexCount ?? effectiveRegexPreset.regexScripts.length)
                      : effectiveRegexPreset.regexScripts.length
                    : 0}
                  )
                </button>
              )}
              {activeCard && (
                <button
                  type="button"
                  onClick={() => {
                    setRegexScope("card");
                    setEditingRegex(null);
                  }}
                  className={`flex-1 rounded-[5px] py-1 cursor-pointer ${
                    regexScope === "card"
                      ? "bg-[#FFFDF8] font-medium text-[#7F2A2A]"
                      : "text-[#6D5A42]"
                  }`}
                >
                  卡片 (
                  {activeCard.isSummary
                    ? (activeCard.regexCount ?? activeCard.regexScripts?.length ?? 0)
                    : (activeCard.regexScripts?.length ?? 0)}
                  )
                </button>
              )}
            </div>

            {regexScope === "preset" && presets.length > 0 && (
              <Select
                tone={selectTone}
                size="xs"
                value={effectiveRegexPreset?.id ?? ""}
                onChange={(val) => {
                  setRegexPresetId(val);
                  setEditingRegex(null);
                }}
                aria-label="选择要查看正则的叙事预设"
                className="mb-2"
                options={presets.map((p) => ({
                  value: p.id,
                  label: `${p.name} (${p.regexCount ?? p.regexScripts.length})`,
                }))}
              />
            )}

            <button
              type="button"
              onClick={() =>
                setEditingRegex({
                  id: "",
                  name: "新正则脚本",
                  enabled: true,
                  findRegex: "",
                  replaceString: "",
                  placement: ["ai_output"],
                  markdownOnly: false,
                  promptOnly: false,
                  runOnEdit: false,
                })
              }
              className={`${btnPrimary} mb-2 w-full`}
            >
              + 新增正则脚本
            </button>

            <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto pr-0.5">
              {currentRegexList.map((rx) => {
                const attr =
                  regexScope === "global"
                    ? classifyGlobalRegexScript(rx, worldbooks)
                    : null;
                return (
                  <button
                    key={rx.id}
                    type="button"
                    onClick={() => setEditingRegex(JSON.parse(JSON.stringify(rx)))}
                    className={`w-full rounded-[8px] border px-2.5 py-2 text-left transition-colors cursor-pointer ${
                      editingRegex?.id === rx.id
                        ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                        : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                    } ${!rx.enabled ? "opacity-65" : ""}`}
                  >
                    <div className="flex items-center justify-between gap-1.5">
                      <span className="truncate text-[13px] font-medium text-[#2C2116]">
                        {rx.name || rx.id}
                      </span>
                      <span
                        className={`shrink-0 text-[11.5px] ${
                          rx.enabled ? "text-[#2E6B4E] font-medium" : "text-[#8A7557]"
                        }`}
                      >
                        {rx.enabled ? "启用" : "停用"}
                      </span>
                    </div>
                    {attr && (
                      <div className="mt-1.5 flex flex-wrap items-center gap-1">
                        <span
                          className={`rounded-full border px-2 py-0.5 text-[11.5px] ${assetBadgeToneClass(
                            attr.tone,
                          )}`}
                        >
                          {attr.label}
                        </span>
                        <span className="rounded-full border border-[#DFCFAF] bg-[#FBF6EA] px-2 py-0.5 text-[11.5px] text-[#7A6347]">
                          {attr.directionLabel}
                        </span>
                      </div>
                    )}
                    <div className="mt-1 truncate font-mono text-[12px] text-[#8B7658]">
                      {rx.findRegex}
                    </div>
                  </button>
                );
              })}
              {currentRegexList.length === 0 && (
                <div className="rounded-[8px] border border-dashed border-[#D8C7A8] p-3 text-center text-[12px] text-[#8B7659]">
                  暂无正则脚本（导入含 extensions.regex_scripts 的酒馆卡会自动解析至此）。
                </div>
              )}
            </div>
          </div>

          <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden p-3.5`}>
            {editingRegex ? (
              <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <input
                    className={`${inputCls} max-w-[260px] font-medium`}
                    value={editingRegex.name}
                    placeholder="脚本名称（例如：隐藏思维链）"
                    onChange={(e) => setEditingRegex({ ...editingRegex, name: e.target.value })}
                  />
                  <label className="inline-flex cursor-pointer items-center gap-1.5 text-[12.5px] text-[#4C3B28]">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={editingRegex.enabled}
                      onChange={(e) =>
                        setEditingRegex({ ...editingRegex, enabled: e.target.checked })
                      }
                    />
                    启用该脚本
                  </label>
                </div>

                <div>
                  <label className="text-[12.5px] font-medium text-[#7A664C]">
                    匹配正则 Find Regex（支持 JS 风格 /pattern/gis 或普通正则）
                  </label>
                  <input
                    className={`${inputCls} font-mono`}
                    placeholder="/<thinking>[\s\S]*?<\/thinking>/gis"
                    value={editingRegex.findRegex}
                    onChange={(e) =>
                      setEditingRegex({ ...editingRegex, findRegex: e.target.value })
                    }
                  />
                </div>

                <div className="flex min-h-0 flex-1 flex-col">
                  <label className="mb-1 text-[12.5px] font-medium text-[#7A664C]">
                    替换文本 Replace String（支持 $1、$2、$& 捕获组，留空即删除匹配项）
                  </label>
                  <textarea
                    className={`${inputCls} min-h-[140px] flex-1 resize-none font-mono leading-relaxed`}
                    value={editingRegex.replaceString}
                    onChange={(e) =>
                      setEditingRegex({ ...editingRegex, replaceString: e.target.value })
                    }
                  />
                </div>

                <div className="flex flex-wrap items-center gap-4 text-[12.5px] text-[#4C3B28]">
                  <span className="text-[#7A664C]">作用时机：</span>
                  <label className="inline-flex cursor-pointer items-center gap-1">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={editingRegex.placement.includes("user_input")}
                      onChange={() => toggleRegexPlacement("user_input")}
                    />
                    用户输入
                  </label>
                  <label className="inline-flex cursor-pointer items-center gap-1">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={editingRegex.placement.includes("ai_output")}
                      onChange={() => toggleRegexPlacement("ai_output")}
                    />
                    角色回复
                  </label>
                  <label className="inline-flex cursor-pointer items-center gap-1">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={editingRegex.placement.includes("prompt_only")}
                      onChange={() => toggleRegexPlacement("prompt_only")}
                    />
                    历史上下文发送前
                  </label>
                  <label className="inline-flex cursor-pointer items-center gap-1">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={editingRegex.placement.includes("world_info")}
                      onChange={() => toggleRegexPlacement("world_info")}
                    />
                    世界书
                  </label>
                  <label className="inline-flex cursor-pointer items-center gap-1">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={editingRegex.placement.includes("reasoning")}
                      onChange={() => toggleRegexPlacement("reasoning")}
                    />
                    思维链
                  </label>
                </div>

                <div className="flex flex-wrap items-center gap-4 text-[12px] text-[#4C3B28]">
                  <label className="inline-flex cursor-pointer items-center gap-1">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={editingRegex.markdownOnly}
                      onChange={(e) =>
                        setEditingRegex({ ...editingRegex, markdownOnly: e.target.checked })
                      }
                    />
                    仅影响展示（markdownOnly）
                  </label>
                  <label className="inline-flex cursor-pointer items-center gap-1">
                    <input
                      type="checkbox"
                      className={checkCls}
                      checked={editingRegex.promptOnly}
                      onChange={(e) =>
                        setEditingRegex({ ...editingRegex, promptOnly: e.target.checked })
                      }
                    />
                    仅影响提示词（promptOnly）
                  </label>
                </div>

                <div className="mt-auto flex items-center justify-between border-t border-[#E4D5B8] pt-3">
                  {editingRegex.id ? (
                    <button
                      type="button"
                      onClick={() => void handleDeleteRegex(editingRegex.id)}
                      disabled={busy}
                      className="rounded-[7px] border border-[#DFB5AE] bg-[#FAF0EE] px-2.5 py-1.5 text-[12px] text-[#9A3535]"
                    >
                      删除脚本
                    </button>
                  ) : (
                    <span />
                  )}
                  <button
                    type="button"
                    onClick={() => void handleSaveRegex()}
                    disabled={busy || !editingRegex.findRegex.trim()}
                    className={btnPrimary}
                  >
                    保存正则脚本
                  </button>
                </div>
              </div>
            ) : (
              <div className="flex h-full items-center justify-center text-[13px] text-[#7D6A50]">
                选择左侧正则脚本查看/编辑，或点击「+ 新增正则脚本」
              </div>
            )}
          </div>
        </div>
      )}

      {/* ── SECTION 4: CUSTOMIZABLE INK TYPOGRAPHY (`墨韵排版`) ────────── */}
      {section === "typography" && (
        <div
          ref={typographySectionRef}
          className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-y-auto p-3.5 lg:overflow-hidden lg:grid-cols-[minmax(0,1.2fr)_minmax(280px,0.8fr)]"
        >
          {/* Left: Reference Palettes + Global Size + Per-Role Ink Controls */}
          <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden`}>
            <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-3.5">
              {/* Reference Palette Presets */}
              <div>
                <div className="mb-2 flex items-center justify-between">
                  <span className="text-[13.5px] font-medium text-[#3A2C1D]">
                    参考色盘方案（一键切换，随时可微调任意单项）
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      updateTypography(createDefaultTypographyConfig());
                      void theaterApi
                        .setTypographyGuide(false)
                        .then(() => reloadAll())
                        .catch(() => {
                          /* non-fatal */
                        });
                      showFlash("已恢复默认「四墨典籍」排版");
                    }}
                    className={btnInk}
                  >
                    恢复默认
                  </button>
                </div>
                <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                  {TYPOGRAPHY_PALETTE_PRESETS.map((p) => {
                    const active = typography.presetId === p.id;
                    const dots = isDarkCodex
                      ? (darkPresetPreviewDots[p.id] ?? p.previewDots)
                      : p.previewDots;
                    return (
                      <button
                        key={p.id}
                        type="button"
                        onClick={() => updateTypography(applyPalettePreset(typography, p.id))}
                        className={`rounded-[8px] border p-2.5 text-left transition-colors cursor-pointer ${
                          active
                            ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                            : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                        }`}
                      >
                        <div className="flex items-center justify-between gap-1">
                          <span className="text-[13px] font-medium text-[#2C2116]">{p.name}</span>
                          <span className="flex items-center gap-1">
                            {dots.map((hex, i) => (
                              <span
                                key={i}
                                className={`h-2.5 w-2.5 rounded-full border ${
                                  isDarkCodex ? "border-white/25" : "border-black/15"
                                }`}
                                style={{ backgroundColor: hex }}
                              />
                            ))}
                          </span>
                        </div>
                        <div className="mt-1 line-clamp-2 text-[12px] leading-snug text-[#7D694F]">
                          {p.hint}
                        </div>
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Global Reading Size, Line Height & Worldbook Gloss */}
              <div className="rounded-[8px] border border-[#E5D7BC] bg-[#F7EFE0]/70 p-3.5">
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <div>
                    <div className="mb-1 flex items-center justify-between text-[12.5px] text-[#5A4731]">
                      <span>正文字号</span>
                      <span className="font-mono">{typography.baseFontSize.toFixed(1)} px</span>
                    </div>
                    <input
                      type="range"
                      min="13"
                      max="21"
                      step="0.5"
                      className="w-full cursor-pointer accent-[#8E3535]"
                      value={typography.baseFontSize}
                      onChange={(e) =>
                        updateTypography({
                          ...typography,
                          baseFontSize: Number(e.target.value),
                        })
                      }
                    />
                  </div>
                  <div>
                    <div className="mb-1 flex items-center justify-between text-[12.5px] text-[#5A4731]">
                      <span>行距疏密</span>
                      <span className="font-mono">{typography.lineHeight.toFixed(2)}</span>
                    </div>
                    <input
                      type="range"
                      min="1.55"
                      max="2.2"
                      step="0.05"
                      className="w-full cursor-pointer accent-[#8E3535]"
                      value={typography.lineHeight}
                      onChange={(e) =>
                        updateTypography({
                          ...typography,
                          lineHeight: Number(e.target.value),
                        })
                      }
                    />
                  </div>
                </div>

                <div className="mt-2.5 space-y-2 border-t border-[#E4D5B8] pt-2.5 text-[12.5px]">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                      <input
                        type="checkbox"
                        className={checkCls}
                        checked={typography.inferActionDialogue}
                        onChange={(e) =>
                          updateTypography({
                            ...typography,
                            inferActionDialogue: e.target.checked,
                          })
                        }
                      />
                      自动识别括号动作外的裸台词为角色对白（兼容不写引号的剧本式回复）
                    </label>
                  </div>

                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                      <input
                        type="checkbox"
                        className={checkCls}
                        checked={typography.worldbookGlossEnabled}
                        onChange={(e) =>
                          updateTypography({
                            ...typography,
                            worldbookGlossEnabled: e.target.checked,
                          })
                        }
                      />
                      正文自动着色标注世界书与动态实体（物品 / 地点 / 人物 + 悬停查看注脚）
                    </label>
                    {typography.worldbookGlossEnabled && (
                      <label className="inline-flex items-center gap-1.5 text-[12px] text-[#6E5A42]">
                        <span>典籍注脚墨色</span>
                        <input
                          type="color"
                          value={typography.worldbookGlossColor}
                          onChange={(e) =>
                            updateTypography({
                              ...typography,
                              worldbookGlossColor: e.target.value,
                            })
                          }
                          className="h-5 w-6 cursor-pointer rounded border border-[#D4C2A2] bg-transparent p-0"
                        />
                      </label>
                    )}
                  </div>

                  <div className="flex flex-col gap-1 border-t border-[#E8DAC0]/70 pt-2">
                    <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                      <input
                        type="checkbox"
                        className={checkCls}
                        checked={typography.injectTypographyGuide}
                        onChange={(e) => {
                          const nextEnabled = e.target.checked;
                          updateTypography({
                            ...typography,
                            injectTypographyGuide: nextEnabled,
                          });
                          void theaterApi
                            .setTypographyGuide(nextEnabled)
                            .then(() => {
                              setNotice(
                                nextEnabled
                                  ? "已开启外部预设标点提示注入（模型将用『』标物品/专名、【】标场景抬头）"
                                  : "已关闭外部预设标点提示注入",
                              );
                              return onRefreshState?.();
                            })
                            .catch((err) => {
                              setNotice(`同步标点提示开关失败：${String(err)}`);
                            });
                        }}
                      />
                      向外部预设注入语义标点引导（提示模型用『』标关键物品/法术/专名、【】标场景抬头）
                    </label>
                    <p className="pl-5 text-[12px] leading-relaxed text-[#836F54]">
                      默认关闭；内置预设已自带该约定。使用 Meowssiah 等外部预设时可按需开启——注入位于静态系统前缀，首次开关会刷新一次云端 Prompt Cache，后续轮次保持高命中。
                    </p>
                  </div>

                  {/* Tactile Acoustic Foley & Custom Sample-Pack Extensibility */}
                  <div className="space-y-2 border-t border-[#E8DAC0] pt-2.5">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-medium text-[#4C3B28]">
                        交互音效与可扩展音色包（物理声学 / 真实采样槽位）
                      </span>
                      <div className="flex flex-wrap items-center gap-1.5">
                        {(
                          [
                            ["click_primary", "试听轻点"],
                            ["page_forward", "试听翻页"],
                            ["seal", "试听落印"],
                          ] as const
                        ).map(([cue, lbl]) => (
                          <button
                            key={cue}
                            type="button"
                            onClick={() => theaterFoley.playCue(cue, { forcePreview: true })}
                            className="rounded border border-[#D4C09B] bg-[#FBF6EA] px-2.5 py-0.5 text-[12px] text-[#5B452E] hover:border-[#8E3535] hover:text-[#7D2828] cursor-pointer"
                          >
                            {lbl}
                          </button>
                        ))}
                      </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-2">
                      <div className="inline-flex items-center gap-1 rounded-[8px] border border-[#DFCEA9] bg-[#F4EAD6]/70 p-0.5 text-[12px]">
                        {BUILTIN_FOLEY_PROFILES.map((prof) => {
                          const active = typography.foleyProfile === prof.id;
                          return (
                            <button
                              key={prof.id}
                              type="button"
                              title={prof.hint}
                              onClick={() => {
                                updateTypography({ ...typography, foleyProfile: prof.id });
                                theaterFoley.setConfig({
                                  profile: prof.id,
                                  volume: typography.foleyVolume,
                                });
                                if (prof.id !== "silent") {
                                  theaterFoley.playCue("click_soft", { forcePreview: true });
                                }
                              }}
                              className={`rounded-[6px] px-2.5 py-0.5 transition-colors cursor-pointer ${
                                active
                                  ? "bg-[#3B2E24] font-medium text-[#FBF5E8]"
                                  : "text-[#6D5B47] hover:text-[#2B231E]"
                              }`}
                            >
                              {prof.label}
                            </button>
                          );
                        })}
                      </div>

                      {typography.foleyProfile !== "silent" && (
                        <label className="inline-flex items-center gap-2 text-[12px] text-[#6E5A42]">
                          <span>音量 {Math.round(typography.foleyVolume * 100)}%</span>
                          <input
                            type="range"
                            min={0}
                            max={1}
                            step={0.05}
                            value={typography.foleyVolume}
                            onChange={(e) => {
                              const nextVol = Number(e.target.value);
                              updateTypography({ ...typography, foleyVolume: nextVol });
                              theaterFoley.setConfig({
                                profile: typography.foleyProfile,
                                volume: nextVol,
                              });
                            }}
                            className="w-24 accent-[#8E3535] cursor-pointer"
                          />
                        </label>
                      )}
                    </div>

                    <div className="flex flex-wrap items-center gap-1.5 text-[12px] text-[#7D6A50]">
                      <span>挂载真实音频采样（.wav/.ogg/.mp3）：</span>
                      {(
                        [
                          ["click_soft", "轻点"],
                          ["page_forward", "翻页"],
                          ["seal", "落印"],
                        ] as const
                      ).map(([cue, lbl]) => (
                        <label
                          key={`custom-sample-${cue}`}
                          className="inline-flex cursor-pointer items-center gap-1 rounded border border-[#D4C09B] bg-[#FFFDF8] px-2.5 py-0.5 text-[#5B452E] hover:border-[#8E3535]"
                        >
                          <span>
                            {customFoleyNames[cue]
                              ? `${lbl}: ${customFoleyNames[cue]}`
                              : `替换${lbl}`}
                          </span>
                          <input
                            type="file"
                            accept="audio/wav,audio/ogg,audio/mpeg,.wav,.ogg,.mp3"
                            className="hidden"
                            onChange={(e) => {
                              const f = e.target.files?.[0];
                              e.target.value = "";
                              if (!f) return;
                              void f.arrayBuffer().then(async (buf) => {
                                const ok = await theaterFoley.loadCustomSample(cue, buf, f.name);
                                if (ok) {
                                  setCustomFoleyNames(theaterFoley.getCustomSampleNames());
                                  theaterFoley.playCue(cue, { forcePreview: true });
                                  setNotice(`已为「${lbl}」挂载自定义音频采样：${f.name}`);
                                } else {
                                  setNotice(`音频解码失败：${f.name}`);
                                }
                              });
                            }}
                          />
                        </label>
                      ))}
                    </div>
                  </div>

                  <div className="flex flex-wrap items-center gap-x-4 gap-y-1.5 border-t border-[#E8DAC0] pt-2">
                    <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                      <input
                        type="checkbox"
                        className={checkCls}
                        checked={typography.showThinkingPanel}
                        onChange={(e) =>
                          updateTypography({
                            ...typography,
                            showThinkingPanel: e.target.checked,
                          })
                        }
                      />
                      显示思考链「✦ 思绪折页」
                    </label>
                    <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                      <input
                        type="checkbox"
                        className={checkCls}
                        checked={typography.showModelLogo}
                        onChange={(e) =>
                          updateTypography({
                            ...typography,
                            showModelLogo: e.target.checked,
                          })
                        }
                      />
                      显示模型厂商 Logo
                    </label>
                    <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                      <input
                        type="checkbox"
                        className={checkCls}
                        checked={typography.showMetricsFooter}
                        onChange={(e) =>
                          updateTypography({
                            ...typography,
                            showMetricsFooter: e.target.checked,
                          })
                        }
                      />
                      显示消耗 / TPS / 缓存 / 费用铭文
                    </label>
                    <div className="inline-flex items-center gap-1.5 text-[12px] text-[#6E5A42]">
                      <span>计价币种</span>
                      <Select
                        tone={selectTone}
                        size="xs"
                        aria-label="计价币种"
                        className="w-auto min-w-[138px]"
                        value={typography.currencyUnit}
                        onChange={(val) =>
                          updateTypography({
                            ...typography,
                            currencyUnit: val === "USD" ? "USD" : "CNY",
                          })
                        }
                        options={[
                          { value: "CNY", label: `¥ 人民币 (按 ${typography.cnyRate})` },
                          { value: "USD", label: "$ 美元" },
                        ]}
                      />
                    </div>
                  </div>
                </div>
              </div>

              {/* Per-Semantic-Role Customizer */}
              <div className="space-y-2">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-[13.5px] font-medium text-[#3A2C1D]">
                    分项文本样式（颜色 / 粗体 / 斜体 / 下划线 / 微底纹 / 字号比例）
                  </span>
                  {isDarkCodex && (
                    <span className="text-[12px] text-[#8E7858]">
                      当前为暗夜模式 · 墨色已自动按所选色相提亮适配
                    </span>
                  )}
                </div>
                {SEMANTIC_ROLE_META.map(({ key, label, tokenHint }) => {
                  const st = typography.roles[key];
                  const displaySt = isDarkCodex ? darkAdaptedTypography.roles[key] : st;
                  return (
                    <div
                      key={key}
                      className="rounded-[8px] border border-[#E4D5B8] bg-[#FFFDF8] p-3"
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex items-baseline gap-2">
                          <span
                            data-testid={`typography-role-label-${key}`}
                            className={
                              displaySt.subtleBg
                                ? "rounded-[4px] px-1.5 py-[1px] text-[13.5px]"
                                : "text-[13.5px]"
                            }
                            style={{
                              color: displaySt.color,
                              fontWeight: displaySt.bold
                                ? key === "dialogue"
                                  ? 500
                                  : 600
                                : 400,
                              fontStyle: displaySt.italic ? "italic" : "normal",
                              textDecoration: displaySt.underline ? "underline dotted" : "none",
                              backgroundColor: displaySt.subtleBg
                                ? `${displaySt.color}18`
                                : undefined,
                            }}
                          >
                            {label}
                          </span>
                          <span className="text-[12px] text-[#8E7858]">{tokenHint}</span>
                        </div>

                        <div className="flex flex-wrap items-center gap-1.5 text-[12px]">
                          <button
                            type="button"
                            onClick={() => updateRoleStyle(key, { bold: !st.bold })}
                            className={`rounded border px-2 py-0.5 font-semibold transition-colors cursor-pointer ${
                              st.bold
                                ? "border-[#8E3535] bg-[#F5E1DC] text-[#7D2828]"
                                : "border-[#DDD0B6] bg-[#FAF4E8] text-[#6E5C45]"
                            }`}
                            title="切换粗体"
                          >
                            B 粗体
                          </button>
                          <button
                            type="button"
                            onClick={() => updateRoleStyle(key, { italic: !st.italic })}
                            className={`rounded border px-2 py-0.5 italic transition-colors cursor-pointer ${
                              st.italic
                                ? "border-[#8E3535] bg-[#F5E1DC] text-[#7D2828]"
                                : "border-[#DDD0B6] bg-[#FAF4E8] text-[#6E5C45]"
                            }`}
                            title="切换斜体"
                          >
                            I 斜体
                          </button>
                          <button
                            type="button"
                            onClick={() => updateRoleStyle(key, { underline: !st.underline })}
                            className={`rounded border px-2 py-0.5 underline transition-colors cursor-pointer ${
                              st.underline
                                ? "border-[#8E3535] bg-[#F5E1DC] text-[#7D2828]"
                                : "border-[#DDD0B6] bg-[#FAF4E8] text-[#6E5C45]"
                            }`}
                            title="切换下划线"
                          >
                            U 划线
                          </button>
                          <button
                            type="button"
                            onClick={() => updateRoleStyle(key, { subtleBg: !st.subtleBg })}
                            className={`rounded border px-2 py-0.5 transition-colors cursor-pointer ${
                              st.subtleBg
                                ? "border-[#8E3535] bg-[#F5E1DC] text-[#7D2828]"
                                : "border-[#DDD0B6] bg-[#FAF4E8] text-[#6E5C45]"
                            }`}
                            title="切换淡纸底纹"
                          >
                            微底纹
                          </button>
                          <Select
                            tone={selectTone}
                            size="xs"
                            aria-label={`${label} 相对正文字号缩放`}
                            className="w-auto min-w-[72px]"
                            value={String(st.fontScale)}
                            onChange={(val) =>
                              updateRoleStyle(key, { fontScale: Number(val) })
                            }
                            title="相对正文字号缩放"
                            options={[
                              { value: "0.9", label: "90%" },
                              { value: "0.95", label: "95%" },
                              { value: "0.97", label: "97%" },
                              { value: "1", label: "100%" },
                              { value: "1.02", label: "102%" },
                              { value: "1.05", label: "105%" },
                              { value: "1.1", label: "110%" },
                            ]}
                          />
                        </div>
                      </div>

                      {/* Ink swatches + free color picker */}
                      <div className="mt-2 flex flex-wrap items-center gap-1.5">
                        {PARCHMENT_INK_SWATCHES.map((sw) => {
                          const selected = st.color.toLowerCase() === sw.hex.toLowerCase();
                          return (
                            <button
                              key={sw.hex}
                              type="button"
                              onClick={() => updateRoleStyle(key, { color: sw.hex })}
                              title={`${sw.name} (${sw.hex})`}
                              className={`h-5 w-5 rounded-full border transition-transform cursor-pointer ${
                                selected
                                  ? isDarkCodex
                                    ? "scale-110 border-white ring-2 ring-[#E2C287]"
                                    : "scale-110 border-[#2B1F16] ring-2 ring-[#C5A265]"
                                  : isDarkCodex
                                    ? "border-white/30 hover:scale-105"
                                    : "border-black/20 hover:scale-105"
                              }`}
                              style={{ backgroundColor: sw.hex }}
                            />
                          );
                        })}
                        <label
                          className="ml-1 inline-flex cursor-pointer items-center gap-1 rounded border border-[#DDD0B6] bg-[#FAF4E8] px-2 py-0.5 text-[12px] text-[#6B5842]"
                          title={
                            isDarkCodex
                              ? `自由取色（原色 ${st.color.toUpperCase()} · 暗夜适配 ${displaySt.color.toUpperCase()}）`
                              : "自由取色"
                          }
                        >
                          <input
                            type="color"
                            value={st.color}
                            onChange={(e) => updateRoleStyle(key, { color: e.target.value })}
                            className="h-3.5 w-4 cursor-pointer border-0 bg-transparent p-0"
                          />
                          <span className="font-mono">{st.color.toUpperCase()}</span>
                        </label>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          </div>

          {/* Right: Real-time Sample Page Preview (`暗夜实景` / `羊皮纸实景`) */}
          <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden p-4`}>
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2 border-b border-[#E3D3B3] pb-2">
              <div className="flex flex-col">
                <span className="text-[13.5px] font-semibold text-[#2E2317]">
                  {previewIsDark ? "暗夜实景样张预览" : "羊皮纸实景样张预览"}
                </span>
                <span className="text-[12px] text-[#8A7557]">
                  实时同步至《妮可冒险谭》· 悬停虚线词可看世界书注脚
                </span>
              </div>
              <div
                role="group"
                aria-label="预览底色切换"
                className="inline-flex shrink-0 items-center gap-0.5 rounded-[7px] border p-0.5 text-[12px]"
                style={{
                  backgroundColor: isDarkCodex ? "#17191E" : "rgba(244, 234, 214, 0.78)",
                  borderColor: isDarkCodex ? "rgba(148, 163, 184, 0.28)" : "#DFCEA9",
                }}
              >
                <button
                  type="button"
                  data-testid="typography-preview-toggle-dark"
                  aria-pressed={previewIsDark}
                  onClick={() => setPreviewSurfaceOverride("dark")}
                  className="rounded-[5px] px-2 py-0.5 transition-colors cursor-pointer"
                  style={
                    previewIsDark
                      ? {
                          backgroundColor: isDarkCodex ? "#E2C287" : "#252932",
                          color: isDarkCodex ? "#15171C" : "#F3F4F6",
                          fontWeight: 600,
                        }
                      : {
                          backgroundColor: "transparent",
                          color: isDarkCodex ? "#9CA3AF" : "#6D5B47",
                        }
                  }
                >
                  暗夜实景
                </button>
                <button
                  type="button"
                  data-testid="typography-preview-toggle-parchment"
                  aria-pressed={!previewIsDark}
                  onClick={() => setPreviewSurfaceOverride("parchment")}
                  className="rounded-[5px] px-2 py-0.5 transition-colors cursor-pointer"
                  style={
                    !previewIsDark
                      ? {
                          backgroundColor: isDarkCodex ? "#E2C287" : "#3B2E24",
                          color: isDarkCodex ? "#15171C" : "#FBF5E8",
                          fontWeight: 600,
                        }
                      : {
                          backgroundColor: "transparent",
                          color: isDarkCodex ? "#9CA3AF" : "#6D5B47",
                        }
                  }
                >
                  羊皮纸实景
                </button>
              </div>
            </div>
            <div
              data-testid="typography-preview-box"
              data-preview-surface={previewIsDark ? "dark" : "parchment"}
              className="min-h-0 flex-1 overflow-y-auto rounded-[10px] border p-4 whitespace-pre-wrap shadow-inner"
              style={{
                backgroundColor: previewIsDark ? "#1B1D22" : "#FBF7EE",
                borderColor: previewIsDark ? "rgba(148, 163, 184, 0.26)" : "#E2D2B2",
                color: previewTypography.roles.narration.color,
                fontSize: `${typography.baseFontSize}px`,
                lineHeight: typography.lineHeight,
              }}
            >
              {samplePreviewRuns.map((run, idx) =>
                renderTheaterStyledRun(
                  run,
                  run.text,
                  `tp-${idx}`,
                  previewTypography,
                  undefined,
                  false,
                  previewIsDark,
                ),
              )}
            </div>
            <div className="mt-2.5 text-[12px] leading-relaxed text-[#7D6950]">
              注：暗夜与自适应舞台会自动按所选色相提升亮度以保证可读性；角色卡若自带显式{" "}
              <code className="font-mono">&lt;font color&gt;</code> 或{" "}
              <code className="font-mono">&lt;span style=&quot;color&quot;&gt;</code>{" "}
              标签，将自动优先保留卡片原色并适配当前明暗对比度。
            </div>
          </div>
        </div>
      )}

      {/* ── SECTION 4.5: PER-MODEL DEDICATED PROFILES ────────────────────── */}
      {section === "models" && (
        <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-y-auto p-3.5 md:overflow-hidden md:grid-cols-[268px_minmax(0,1fr)]">
          {/* Left: Saved Model Profiles + Quick-Add from Configured Models */}
          <div className={`${cardBg} flex min-h-0 flex-col p-2.5 gap-2`}>
            <GrimoireButton
              variant="seal"
              size="sm"
              onClick={() => {
                setSelectedModelProfileId("__new__");
                setModelProfileDraft(
                  createEmptyModelProfile(
                    initialModelTarget?.provider ?? codexRuntimeConfig?.reason_primary?.provider ?? "",
                    initialModelTarget?.model ?? codexRuntimeConfig?.reason_primary?.model ?? "",
                  ),
                );
              }}
              className="w-full"
            >
              + 新建模型专属配置
            </GrimoireButton>

            <div className="min-h-0 flex-1 space-y-2 overflow-y-auto pr-0.5">
              <div>
                <div className="mb-1 px-1 text-[12px] font-medium tracking-wider text-[#8C7554]">
                  已保存档案 ({modelProfiles.length})
                </div>
                {modelProfiles.length === 0 ? (
                  <div className="rounded-[7px] border border-dashed border-[#D8C5A0] px-2.5 py-2 text-[12px] text-[#8B7658]">
                    尚未创建模型专属档案；所有模型目前统一使用当前叙事预设参数。
                  </div>
                ) : (
                  <div className="space-y-1.5">
                    {modelProfiles.map((prof) => {
                      const active = selectedModelProfileId === prof.id;
                      const hasCustomPrice =
                        typeof prof.priceInputPerM === "number" ||
                        typeof prof.priceOutputPerM === "number";
                      return (
                        <button
                          key={prof.id}
                          type="button"
                          onClick={() => {
                            setSelectedModelProfileId(prof.id);
                            setModelProfileDraft(JSON.parse(JSON.stringify(prof)));
                          }}
                          className={`w-full rounded-[8px] border px-2.5 py-2 text-left transition-colors cursor-pointer ${
                            active
                              ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                              : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                          }`}
                        >
                          <div className="flex items-center gap-1.5">
                            <TheaterVendorLogo
                              provider={prof.provider}
                              model={prof.model}
                              vendorOverride={prof.vendorLogo}
                              className="h-3.5 w-3.5 shrink-0 text-[#6B5439]"
                            />
                            <span className="truncate text-[13px] font-medium text-[#2C2116]">
                              {prof.displayName || formatShortModelName(prof.model)}
                            </span>
                          </div>
                          <div className="mt-1 flex flex-wrap items-center gap-1 text-[11.5px]">
                            <span className="truncate max-w-[140px] font-mono text-[#8A7557]">
                              {prof.provider || "任意渠道"}
                            </span>
                            {prof.maxTokens && (
                              <span className="rounded bg-[#EAE0CE] px-1.5 py-0.5 font-mono text-[#5B4730]">
                                {prof.maxTokens}t
                              </span>
                            )}
                            {hasCustomPrice && (
                              <span className="rounded bg-[#E6F1EB] px-1.5 py-0.5 text-[#2E5641]">
                                自定单价
                              </span>
                            )}
                          </div>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>

              {configuredModelEntries.length > 0 && (
                <div className="border-t border-[#E6D7BA] pt-2">
                  <div className="mb-1 px-1 text-[12px] font-medium tracking-wider text-[#8C7554]">
                    从已配置模型快速创建
                  </div>
                  <div className="space-y-1">
                    {configuredModelEntries.slice(0, 14).map((entry) => {
                      const existing = findMatchingModelProfile(
                        modelProfiles,
                        entry.provider,
                        entry.model,
                      );
                      return (
                        <button
                          key={`${entry.provider}::${entry.model}`}
                          type="button"
                          onClick={() => {
                            if (existing) {
                              setSelectedModelProfileId(existing.id);
                              setModelProfileDraft(JSON.parse(JSON.stringify(existing)));
                            } else {
                              setSelectedModelProfileId("__new__");
                              setModelProfileDraft(
                                createEmptyModelProfile(entry.provider, entry.model),
                              );
                            }
                          }}
                          className="flex w-full items-center justify-between gap-1.5 rounded-[7px] border border-transparent px-2 py-1.5 text-left text-[12px] text-[#5B4935] hover:border-[#D9C7A3] hover:bg-[#FAF2E1] cursor-pointer"
                        >
                          <div className="flex min-w-0 items-center gap-1.5">
                            <TheaterVendorLogo
                              provider={entry.provider}
                              model={entry.model}
                              vendorOverride={existing?.vendorLogo}
                              className="h-3.5 w-3.5 shrink-0 opacity-75"
                            />
                            <span className="truncate font-mono">{entry.model}</span>
                          </div>
                          <span className="shrink-0 text-[11.5px] text-[#8E7654]">
                            {existing ? "已配置" : "+ 新建"}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}
            </div>
          </div>

          {/* Right: Dedicated Model Profile Editor */}
          {modelProfileDraft ? (
            <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden`}>
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#DECBA8] bg-[#F4E9D6]/65 px-4 py-2.5">
                <div className="flex items-center gap-2.5 min-w-0">
                  <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[3px] border border-[#C8AE82] bg-[#FCF8EE] text-[#5E4831]">
                    <TheaterVendorLogo
                      provider={modelProfileDraft.provider}
                      model={modelProfileDraft.model}
                      vendorOverride={modelProfileDraft.vendorLogo}
                      className="h-4 w-4"
                    />
                  </span>
                  <div className="min-w-0">
                    <div className="truncate text-[14px] font-semibold text-[#2B2015]">
                      {modelProfileDraft.displayName ||
                        modelProfileDraft.model ||
                        "新建模型专属配置"}
                    </div>
                    <div className="text-[12px] text-[#857054]">
                      仅填需要区别于当前预设的项；留空即自动跟随预设
                    </div>
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  {modelProfileDraft.id && (
                    <GrimoireButton
                      variant="danger"
                      size="sm"
                      disabled={busy}
                      onClick={() => void handleDeleteModelProfile(modelProfileDraft.id)}
                    >
                      删除档案
                    </GrimoireButton>
                  )}
                  <GrimoireButton
                    variant="seal"
                    size="md"
                    disabled={busy}
                    onClick={() => void handleSaveModelProfile()}
                  >
                    {busy ? "保存中…" : "保存模型配置"}
                  </GrimoireButton>
                </div>
              </div>

              {/* Engraved Sub-Tab Switcher (`核心` | `采样与协议`) */}
              <div className="flex items-center justify-between gap-3 border-b border-[#DECBA8] px-4 pt-2">
                <div className="grimoire-subtab-bar border-b-0">
                  <button
                    type="button"
                    onClick={() => setModelSubTab("core")}
                    className={`grimoire-subtab ${modelSubTab === "core" ? "active" : ""}`}
                  >
                    <span className="text-[11.5px]">◆</span>
                    核心配置与单价
                  </button>
                  <button
                    type="button"
                    onClick={() => setModelSubTab("overrides")}
                    className={`grimoire-subtab ${modelSubTab === "overrides" ? "active" : ""}`}
                  >
                    <span className="text-[11.5px]">✦</span>
                    采样与协议覆盖
                  </button>
                </div>
                <span className="pb-1.5 text-[12px] text-[#846E50]">
                  {(() => {
                    const count = [
                      modelProfileDraft.temperature,
                      modelProfileDraft.topP,
                      modelProfileDraft.topK,
                      modelProfileDraft.frequencyPenalty,
                      modelProfileDraft.presencePenalty,
                      modelProfileDraft.contextBudgetChars,
                      modelProfileDraft.contextBudgetTokens,
                      modelProfileDraft.roleMergeStrategy,
                      modelProfileDraft.prefillMode,
                      modelProfileDraft.includeStreamUsage,
                    ].filter((v) => v !== null && v !== undefined).length;
                    return count > 0 ? `已自定义 ${count} 项微调覆盖` : "采样与协议均跟随预设";
                  })()}
                </span>
              </div>

              <div className="min-h-0 flex-1 overflow-y-auto p-4 space-y-5">
                {modelSubTab === "core" ? (
                  <>
                    {/* Core 1: Identity & Emblem */}
                    <div className="space-y-2.5">
                      <div className="grimoire-section-rule">
                        <span>I</span>
                        <span>模型识别与徽记</span>
                      </div>
                      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">
                            渠道 Provider（留空=任意）
                          </label>
                          <input
                            className={inputCls}
                            value={modelProfileDraft.provider}
                            placeholder="例如 Gemini / Ortensia"
                            onChange={(e) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                provider: e.target.value,
                              })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">模型 ID（必填）</label>
                          <input
                            className={`${inputCls} font-mono`}
                            value={modelProfileDraft.model}
                            placeholder="例如 gemini-4-argon"
                            onChange={(e) =>
                              setModelProfileDraft({ ...modelProfileDraft, model: e.target.value })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">顶栏简称（可选）</label>
                          <input
                            className={inputCls}
                            value={modelProfileDraft.displayName ?? ""}
                            placeholder="留空则自动精简原名"
                            onChange={(e) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                displayName: e.target.value.trim() ? e.target.value : null,
                              })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">厂商线稿 Logo</label>
                          <Select
                            tone={selectTone}
                            size="sm"
                            aria-label="厂商线稿 Logo"
                            value={modelProfileDraft.vendorLogo ?? ""}
                            onChange={(val) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                vendorLogo: val || null,
                              })
                            }
                            options={[
                              { value: "", label: "自动识别" },
                              ...MODEL_VENDOR_OPTIONS.map((opt) => ({
                                value: opt.id,
                                label: opt.label,
                              })),
                            ]}
                          />
                        </div>
                      </div>
                    </div>

                    {/* Core 2: Thinking & Output Limit */}
                    <div className="space-y-2.5">
                      <div className="grimoire-section-rule">
                        <span>II</span>
                        <span>思考模式与输出篇幅覆盖</span>
                      </div>
                      <div className="grid grid-cols-1 gap-4 md:grid-cols-[236px_minmax(0,1fr)]">
                        <div>
                          <label className="text-[12.5px] font-medium text-[#6B573F]">
                            思考模式（Thinking）
                          </label>
                          <Select
                            tone={selectTone}
                            size="sm"
                            aria-label="思考模式"
                            value={modelProfileDraft.thinkingMode ?? ""}
                            onChange={(val) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                thinkingMode: val || null,
                              })
                            }
                            options={[
                              { value: "", label: "跟随接口默认（推荐）" },
                              { value: "enabled", label: "强制开启 (enabled)" },
                              { value: "disabled", label: "强制关闭 (disabled)" },
                            ]}
                          />
                          <div className="mt-0.5 text-[11.5px] text-[#8D7759]">
                            Gemini 3/4 建议保持跟随默认
                          </div>
                        </div>
                        <div>
                          <div className="mb-1 flex items-center justify-between gap-2">
                            <label className="text-[12.5px] font-medium text-[#6B573F]">
                              最大输出 Token 覆盖
                            </label>
                            <span className="text-[12px] text-[#8D7759]">
                              {modelProfileDraft.maxTokens
                                ? `已覆盖为 ${modelProfileDraft.maxTokens}`
                                : "当前跟随叙事预设"}
                            </span>
                          </div>
                          <div className="flex flex-wrap items-center gap-1.5">
                            {[null, 2048, 4096, 8192, 16384].map((val) => {
                              const active = (modelProfileDraft.maxTokens ?? null) === val;
                              return (
                                <button
                                  key={val === null ? "follow" : val}
                                  type="button"
                                  onClick={() =>
                                    setModelProfileDraft({ ...modelProfileDraft, maxTokens: val })
                                  }
                                  className={`grimoire-choice-plate px-2.5 py-1 text-[12.5px] ${
                                    active ? "active text-[#7C2432] font-medium" : "text-[#584530]"
                                  }`}
                                >
                                  {val === null ? "跟随预设" : `${val / 1024}k`}
                                </button>
                              );
                            })}
                            <input
                              type="number"
                              className={`${inputCls} !w-24 font-mono text-right`}
                              placeholder="自定义"
                              value={modelProfileDraft.maxTokens ?? ""}
                              onChange={(e) =>
                                setModelProfileDraft({
                                  ...modelProfileDraft,
                                  maxTokens: parseOptionalInt(e.target.value),
                                })
                              }
                            />
                          </div>
                        </div>
                      </div>
                    </div>

                    {/* Core 3: Custom Relay Pricing & Notes */}
                    <div className="space-y-2.5">
                      <div className="grimoire-section-rule">
                        <span>III</span>
                        <span>中转站单价（每 1M Token · 可选）</span>
                      </div>
                      <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">报价币种</label>
                          <Select
                            tone={selectTone}
                            size="sm"
                            aria-label="报价币种"
                            value={modelProfileDraft.priceCurrency ?? "USD"}
                            onChange={(val) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                priceCurrency: val as "USD" | "CNY",
                              })
                            }
                            options={[
                              { value: "USD", label: "美元 (USD $)" },
                              { value: "CNY", label: "人民币 (CNY ¥)" },
                            ]}
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">输入单价 / 1M</label>
                          <input
                            type="number"
                            step="0.01"
                            className={`${inputCls} font-mono`}
                            placeholder="内置参考价"
                            value={modelProfileDraft.priceInputPerM ?? ""}
                            onChange={(e) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                priceInputPerM: parseOptionalNum(e.target.value),
                              })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">缓存命中 / 1M</label>
                          <input
                            type="number"
                            step="0.01"
                            className={`${inputCls} font-mono`}
                            placeholder="默认输入价 25%"
                            value={modelProfileDraft.priceCachedInputPerM ?? ""}
                            onChange={(e) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                priceCachedInputPerM: parseOptionalNum(e.target.value),
                              })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">输出单价 / 1M</label>
                          <input
                            type="number"
                            step="0.01"
                            className={`${inputCls} font-mono`}
                            placeholder="内置参考价"
                            value={modelProfileDraft.priceOutputPerM ?? ""}
                            onChange={(e) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                priceOutputPerM: parseOptionalNum(e.target.value),
                              })
                            }
                          />
                        </div>
                      </div>
                      <div>
                        <label className="text-[12.5px] font-medium text-[#7A664C]">模型手记</label>
                        <input
                          className={inputCls}
                          value={modelProfileDraft.notes}
                          placeholder="记录此模型适合的文风、中转站特点或注意事项…"
                          onChange={(e) =>
                            setModelProfileDraft({ ...modelProfileDraft, notes: e.target.value })
                          }
                        />
                      </div>
                    </div>
                  </>
                ) : (
                  /* Overrides Tab: Optional Sampling & Protocol Compatibility */
                  <div className="space-y-5">
                    <div className="space-y-2.5">
                      <div className="grimoire-section-rule">
                        <span>I</span>
                        <span>采样覆盖（留空 = 沿用当前叙事预设）</span>
                      </div>
                      <div className="grid grid-cols-2 gap-3.5 sm:grid-cols-3">
                        <div>
                          <label className="text-[12.5px] font-medium text-[#6B573F]">
                            上下文预算（字符）
                          </label>
                          <input
                            type="number"
                            className={`${inputCls} font-mono`}
                            placeholder="跟随预设 (24000)"
                            value={modelProfileDraft.contextBudgetChars ?? ""}
                            onChange={(e) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                contextBudgetChars: parseOptionalInt(e.target.value),
                              })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#6B573F]">
                            上下文预算（Token）
                          </label>
                          <input
                            type="number"
                            step="1000"
                            min="1000"
                            className={`${inputCls} font-mono`}
                            placeholder="跟随预设"
                            value={modelProfileDraft.contextBudgetTokens ?? ""}
                            onChange={(e) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                contextBudgetTokens: parseOptionalInt(e.target.value),
                              })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#6B573F]">
                            Temperature
                          </label>
                          <input
                            type="number"
                            step="0.05"
                            className={`${inputCls} font-mono`}
                            placeholder="跟随预设"
                            value={modelProfileDraft.temperature ?? ""}
                            onChange={(e) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                temperature: parseOptionalNum(e.target.value),
                              })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#6B573F]">Top P</label>
                          <input
                            type="number"
                            step="0.02"
                            className={`${inputCls} font-mono`}
                            placeholder="跟随预设"
                            value={modelProfileDraft.topP ?? ""}
                            onChange={(e) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                topP: parseOptionalNum(e.target.value),
                              })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#6B573F]">Top K</label>
                          <input
                            type="number"
                            className={`${inputCls} font-mono`}
                            placeholder="跟随预设"
                            value={modelProfileDraft.topK ?? ""}
                            onChange={(e) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                topK: parseOptionalInt(e.target.value),
                              })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#6B573F]">
                            Frequency Penalty
                          </label>
                          <input
                            type="number"
                            step="0.05"
                            className={`${inputCls} font-mono`}
                            placeholder="跟随预设"
                            value={modelProfileDraft.frequencyPenalty ?? ""}
                            onChange={(e) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                frequencyPenalty: parseOptionalNum(e.target.value),
                              })
                            }
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#6B573F]">
                            Presence Penalty
                          </label>
                          <input
                            type="number"
                            step="0.05"
                            className={`${inputCls} font-mono`}
                            placeholder="跟随预设"
                            value={modelProfileDraft.presencePenalty ?? ""}
                            onChange={(e) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                presencePenalty: parseOptionalNum(e.target.value),
                              })
                            }
                          />
                        </div>
                      </div>
                    </div>

                    <div className="space-y-2.5">
                      <div className="grimoire-section-rule">
                        <span>II</span>
                        <span>接口协议兼容（中转站 / 特殊模型）</span>
                      </div>
                      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">消息角色合并策略</label>
                          <Select
                            tone={selectTone}
                            size="sm"
                            aria-label="模型专属消息角色合并策略"
                            value={modelProfileDraft.roleMergeStrategy ?? ""}
                            onChange={(val) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                roleMergeStrategy: (val || null) as TheaterRoleMergeStrategy | null,
                              })
                            }
                            options={[
                              { value: "", label: "跟随叙事预设" },
                              { value: "native", label: "保持原生多角色（保留尾部 system 破甲）" },
                              {
                                value: "merge_consecutive",
                                label: "合并相邻同角色（降级尾部 system）",
                              },
                              { value: "strict_alternating", label: "严格 User/Assistant 交替" },
                            ]}
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">
                            Assistant Prefill 策略
                          </label>
                          <Select
                            tone={selectTone}
                            size="sm"
                            aria-label="模型专属 Assistant Prefill 策略"
                            value={modelProfileDraft.prefillMode ?? ""}
                            onChange={(val) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                prefillMode: (val || null) as TheaterPrefillMode | null,
                              })
                            }
                            options={[
                              { value: "", label: "跟随叙事预设" },
                              { value: "disabled", label: "强制禁用 Prefill" },
                              { value: "assistant_message", label: "尾部 Assistant 续写" },
                              { value: "fallback_user_hint", label: "降级为 User 引导句" },
                            ]}
                          />
                        </div>
                        <div>
                          <label className="text-[12.5px] font-medium text-[#7A664C]">
                            流式 Usage 请求字段
                          </label>
                          <Select
                            tone={selectTone}
                            size="sm"
                            aria-label="流式 Usage 请求字段"
                            value={
                              modelProfileDraft.includeStreamUsage === null ||
                              modelProfileDraft.includeStreamUsage === undefined
                                ? ""
                                : modelProfileDraft.includeStreamUsage
                                  ? "true"
                                  : "false"
                            }
                            onChange={(val) =>
                              setModelProfileDraft({
                                ...modelProfileDraft,
                                includeStreamUsage: val === "" ? null : val === "true",
                              })
                            }
                            options={[
                              { value: "", label: "默认开启（失败自动降级）" },
                              { value: "true", label: "始终附带 stream_options" },
                              { value: "false", label: "禁用（老中转站防报错）" },
                            ]}
                          />
                        </div>
                      </div>
                    </div>
                  </div>
                )}
              </div>
            </div>
          ) : (
            <div className={`${cardBg} flex flex-1 items-center justify-center text-[13px] text-[#7D6A50]`}>
              在左侧选择已有模型档案，或点击「+ 新建模型专属配置」为指定模型定制参数与中转站单价。
            </div>
          )}
        </div>
      )}

      {/* ── SECTION 5: USER PERSONAS ──────────────────────────────────── */}
      {section === "personas" && (
        <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-y-auto p-3.5 md:overflow-hidden md:grid-cols-[268px_minmax(0,1fr)]">
          {/* Left persona list */}
          <div className={`${cardBg} flex min-h-0 flex-col p-2.5`}>
            <GrimoireButton
              variant="seal"
              size="sm"
              onClick={handleCreatePersona}
              disabled={busy}
              className="mb-2.5 w-full"
            >
              + 新建玩家人设
            </GrimoireButton>
            <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto pr-0.5">
              {personas.map((p) => {
                const selected = p.id === selectedPersonaId;
                const isDefault = p.id === defaultPersonaId;
                const isBound = activeSession?.personaId === p.id;
                return (
                  <button
                    key={p.id}
                    type="button"
                    onClick={() => setSelectedPersonaId(p.id)}
                    className={`w-full rounded-[8px] border px-2.5 py-2 text-left transition-colors cursor-pointer ${
                      selected
                        ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                        : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                    }`}
                  >
                    <div className="truncate text-[13px] font-medium text-[#2C2116]">{p.name}</div>
                    <div className="mt-0.5 line-clamp-2 text-[12px] text-[#7A674E]">
                      {p.description.trim() || "（尚未填写人设简介）"}
                    </div>
                    <div className="mt-1.5 flex flex-wrap gap-1 text-[11.5px]">
                      {isDefault && (
                        <span className="rounded bg-[#E5EAF5] px-2 py-0.5 text-[#334A78]">
                          全局默认
                        </span>
                      )}
                      {isBound && (
                        <span className="rounded bg-[#F5E1DC] px-2 py-0.5 text-[#8A3030]">
                          当前篇章
                        </span>
                      )}
                    </div>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Right persona editor */}
          <div className={`${cardBg} flex min-h-0 flex-col gap-3 overflow-y-auto p-4`}>
            {personaDraft ? (
              <>
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#E5D7BC] pb-2.5">
                  <div>
                    <div className="text-[14px] font-semibold text-[#2E2318]">
                      {personaDraft.id ? `编辑人设 · ${personaDraft.name}` : "新建玩家人设档案"}
                    </div>
                    <div className="mt-0.5 text-[12px] text-[#7D6A50]">
                      名称将替换全部开场白与提示词中的 <code className="font-mono">{"{{user}}"}</code>，简介将自动注入酒馆 <code className="font-mono">personaDescription</code> 槽位。
                    </div>
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    {personaDraft.id && personaDraft.id !== defaultPersonaId && (
                      <GrimoireButton
                        variant="parchment"
                        size="sm"
                        disabled={busy}
                        onClick={() => void handleSetDefaultPersona(personaDraft.id)}
                      >
                        设为全局默认
                      </GrimoireButton>
                    )}
                    {personaDraft.id && activeSession && (
                      <GrimoireButton
                        variant="parchment"
                        size="sm"
                        disabled={busy}
                        onClick={() =>
                          void handleBindPersonaToSession(
                            activeSession.personaId === personaDraft.id ? null : personaDraft.id,
                          )
                        }
                      >
                        {activeSession.personaId === personaDraft.id ? "取消篇章绑定" : "用于当前篇章"}
                      </GrimoireButton>
                    )}
                    {personaDraft.id && personas.length > 1 && (
                      <GrimoireButton
                        variant="danger"
                        size="sm"
                        disabled={busy}
                        onClick={() => void handleDeletePersona(personaDraft.id)}
                      >
                        删除
                      </GrimoireButton>
                    )}
                    <GrimoireButton
                      variant="seal"
                      size="md"
                      disabled={busy}
                      onClick={() => void handleSavePersona()}
                    >
                      保存人设档案
                    </GrimoireButton>
                  </div>
                </div>

                <div className="space-y-3">
                  <div>
                    <label className="mb-1 block text-[12.5px] font-medium text-[#5A4732]">
                      玩家称呼（对应 <code className="font-mono">{"{{user}}"}</code>）
                    </label>
                    <input
                      type="text"
                      value={personaDraft.name}
                      onChange={(e) => setPersonaDraft({ ...personaDraft, name: e.target.value })}
                      placeholder="例如：旅人 / 林澄 / 见习魔女"
                      className={inputCls}
                    />
                  </div>

                  <div className="flex flex-1 flex-col">
                    <label className="mb-1 block text-[12.5px] font-medium text-[#5A4732]">
                      人设背景、外貌、性格与能力描述（支持 {"{{char}}"} / {"{{user}}"} 宏）
                    </label>
                    <textarea
                      rows={10}
                      value={personaDraft.description}
                      onChange={(e) =>
                        setPersonaDraft({ ...personaDraft, description: e.target.value })
                      }
                      placeholder="例如：{{user}} 是一名二十岁的魔导机械系二年级生，性格克制温和，随身携带一枚旧黄铜怀表……"
                      className={`${inputCls} font-sans !px-3.5 !py-3 !text-[13.5px] !leading-[1.8] tracking-[0.015em] ${
                        isDarkCodex ? "!text-[#D4DAE4]" : ""
                      } min-h-[220px] resize-y`}
                    />
                  </div>
                </div>
              </>
            ) : (
              <div className="flex flex-1 items-center justify-center text-[13px] text-[#7D6A50]">
                选择左侧玩家人设或点击「+ 新建玩家人设」开始配置。
              </div>
            )}
          </div>
        </div>
      )}

      {/* ── SECTION 6: PROMPT & LOREBOOK HIT INSPECTOR ─────────────────── */}
      {section === "inspector" && activeSession && (
        <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden p-3.5">
          <div className="flex items-center gap-2">
            <input
              className={inputCls}
              placeholder="输入模拟的下一句玩家台词，预览最终发给模型的完整消息栈与命中的世界书……"
              value={previewInput}
              onChange={(e) => setPreviewInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleRunPromptPreview();
              }}
            />
            <button
              type="button"
              onClick={() => void handleRunPromptPreview()}
              disabled={busy}
              className={`${btnPrimary} shrink-0`}
            >
              实时拼装预览
            </button>
          </div>

          {previewTrace ? (
            <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-y-auto lg:overflow-hidden lg:grid-cols-[300px_minmax(0,1fr)]">
              {/* Left: summary + lorebook hits */}
              <div className={`${cardBg} flex min-h-0 flex-col gap-3 overflow-y-auto p-3.5`}>
                <div className="space-y-1 text-[12.5px]">
                  <div className="font-medium text-[#2E2317]">
                    预设：{previewTrace.presetName}
                  </div>
                  <div className="text-[#6F5C43]">
                    模式：{previewTrace.outputMode === "direct_narrative" ? "叙事直出" : "导演 NDJSON"} ·
                    {typeof previewTrace.estimatedTokens === "number" && previewTrace.estimatedTokens > 0
                      ? ` ${previewTrace.estimatedTokens}${previewTrace.contextBudgetTokens ? ` / ${previewTrace.contextBudgetTokens}` : ""} tok ·`
                      : ""}{" "}
                    总字符 {previewTrace.totalChars} · 历史 {previewTrace.historyTurnsIncluded} 轮
                  </div>
                  {previewTrace.appliedRegexNames.length > 0 && (
                    <div className="text-[12px] text-[#5B4631]">
                      生效正则：{previewTrace.appliedRegexNames.join("、")}
                    </div>
                  )}
                  {previewTrace.warnings.map((w, i) => (
                    <div
                      key={i}
                      className="rounded border border-[#DFB5AE] bg-[#FAF0EE] px-2.5 py-1 text-[12px] text-[#9A3535]"
                    >
                      {w}
                    </div>
                  ))}
                </div>

                <div>
                  <div className="mb-1.5 text-[13px] font-medium text-[#3A2C1D]">
                    命中世界书词条（{previewTrace.lorebookHits.length}）
                  </div>
                  <div className="space-y-1.5">
                    {previewTrace.lorebookHits.map((hit, i) => (
                      <div
                        key={`${hit.entryId}_${i}`}
                        className="rounded-[7px] border border-[#E6D7BC] bg-[#FFFDF8] p-2.5 text-[12.5px]"
                      >
                        <div className="flex items-center justify-between gap-1 font-medium text-[#2F2418]">
                          <span className="truncate">{hit.entryName}</span>
                          <span className="shrink-0 rounded bg-[#F5E1DC] px-2 py-0.5 text-[11.5px] text-[#8A3030]">
                            {hit.reason}
                          </span>
                        </div>
                        <div className="mt-1 text-[12px] text-[#836F54]">
                          {hit.worldbookName} ·{" "}
                          {THEATER_LOREBOOK_POSITION_LABELS[hit.position] ?? hit.position}
                          {hit.position === "at_depth"
                            ? `(${hit.depth})`
                            : hit.position === "outlet" && hit.outletName?.trim()
                              ? `(${hit.outletName.trim()})`
                              : ""}{" "}
                          · {hit.chars} 字
                        </div>
                      </div>
                    ))}
                    {previewTrace.lorebookHits.length === 0 && (
                      <div className="text-[12.5px] text-[#8D785B]">本轮未命中任何世界书词条。</div>
                    )}
                  </div>
                </div>
              </div>

              {/* Right: assembled messages[] stack (Dual View: Raw Slot Assembly vs SPreset Final Request) */}
              <div className={`${cardBg} min-h-0 flex flex-col gap-2.5 overflow-hidden p-3.5`}>
                {(() => {
                  const spReq = previewSPresetResult?.request as Record<string, unknown> | undefined;
                  const spMessages = Array.isArray(spReq?.messages)
                    ? (spReq.messages as Array<Record<string, unknown>>)
                    : [];
                  const spTools = Array.isArray(spReq?.tools)
                    ? (spReq.tools as Array<Record<string, unknown>>)
                    : [];
                  const showingSPreset = inspectorView === "spreset" && Boolean(previewSPresetResult);
                  return (
                    <>
                      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#E4D5B8] pb-2">
                        <div className="inline-flex items-center rounded-full border border-[#C5A265]/45 bg-[#F4E9D6]/85 p-0.5 text-[12.5px]">
                          <button
                            type="button"
                            onClick={() => setInspectorView("raw")}
                            className={`rounded-full px-3 py-0.5 transition-colors cursor-pointer ${
                              !showingSPreset
                                ? "bg-[#8E3535] text-[#FDF8EE] font-medium"
                                : "text-[#6D5B47] hover:text-[#2B231E]"
                            }`}
                          >
                            原始槽位装配 ({previewTrace.messages.length} 条)
                          </button>
                          {previewSPresetResult && (
                            <button
                              type="button"
                              onClick={() => setInspectorView("spreset")}
                              className={`rounded-full px-3 py-0.5 transition-colors cursor-pointer ${
                                showingSPreset
                                  ? "bg-[#38487E] text-[#FDF8EE] font-medium"
                                  : "text-[#6D5B47] hover:text-[#2B231E]"
                              }`}
                            >
                              ✦ SPreset 最终发包 ({spMessages.length} 条
                              {spTools.length > 0 ? ` · 工具 ${spTools.length}` : ""})
                            </button>
                          )}
                        </div>
                        {previewPreparedMeta?.source && (
                          <span className="font-mono text-[12px] text-[#7D684A]">
                            source={previewPreparedMeta.source}
                            {previewPreparedMeta.model ? ` · ${previewPreparedMeta.model}` : ""}
                          </span>
                        )}
                      </div>

                      <div className="min-h-0 flex-1 space-y-2 overflow-y-auto pr-0.5">
                        {showingSPreset && previewSPresetResult ? (
                          <>
                            {/* SPreset Request Metadata Strip */}
                            <div className="flex flex-wrap items-center gap-1.5 rounded-[8px] border border-[#D8C5A0] bg-[#FAF4E8] px-3 py-2 text-[12px] text-[#4E3D2A]">
                              <span className="rounded bg-[#EEF1FA] px-2 py-0.5 font-mono text-[11.5px] text-[#38487E]">
                                messages: {spMessages.length}
                              </span>
                              <span className="rounded bg-[#EEF1FA] px-2 py-0.5 font-mono text-[11.5px] text-[#38487E]">
                                tools: {spTools.length}
                              </span>
                              {spReq?.tool_choice !== undefined && (
                                <span className="rounded bg-[#F2E6D2] px-2 py-0.5 font-mono text-[11.5px]">
                                  tool_choice: {JSON.stringify(spReq.tool_choice)}
                                </span>
                              )}
                              {spReq?.toolConfig !== undefined && (
                                <span className="rounded bg-[#F2E6D2] px-2 py-0.5 font-mono text-[11.5px]">
                                  toolConfig: {JSON.stringify(spReq.toolConfig)}
                                </span>
                              )}
                              {spReq?.reasoning_effort !== undefined && (
                                <span className="rounded bg-[#F2E6D2] px-2 py-0.5 font-mono text-[11.5px]">
                                  reasoning_effort: {String(spReq.reasoning_effort)}
                                </span>
                              )}
                            </div>

                            {previewSPresetResult.warnings.length > 0 && (
                              <div className="space-y-1">
                                {previewSPresetResult.warnings.map((w, wi) => (
                                  <div
                                    key={wi}
                                    className="rounded border border-[#DFB5AE] bg-[#FAF0EE] px-2.5 py-1 text-[12px] text-[#9A3535]"
                                  >
                                    SPreset 提示：{w}
                                  </div>
                                ))}
                              </div>
                            )}

                            {spTools.length > 0 && (
                              <div className="rounded-[8px] border border-[#D0D7EE] bg-[#F7F9FE]">
                                <button
                                  type="button"
                                  onClick={() => setExpandedSpresetTools((v) => !v)}
                                  className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-[12.5px] text-[#38487E] cursor-pointer"
                                >
                                  <span className="font-medium">
                                    已注入工具声明 ({spTools.length})：
                                    {spTools
                                      .map((t) => {
                                        const fn = t.function as Record<string, unknown> | undefined;
                                        return String(fn?.name ?? t.name ?? "tool");
                                      })
                                      .join(", ")}
                                  </span>
                                  <span className="text-[12px]">
                                    {expandedSpresetTools ? "▲" : "▼"}
                                  </span>
                                </button>
                                {expandedSpresetTools && (
                                  <pre className="max-h-60 overflow-auto whitespace-pre-wrap border-t border-[#DDE3F4] bg-[#FBFCFF] p-3 font-mono text-[12px] leading-relaxed text-[#2C3658]">
                                    {JSON.stringify(spTools, null, 2)}
                                  </pre>
                                )}
                              </div>
                            )}

                            {spMessages.map((msg, idx) => {
                              const open = expandedSpresetMsgIdx === idx;
                              const role = String(msg.role ?? "user");
                              const contentStr =
                                typeof msg.content === "string"
                                  ? msg.content
                                  : msg.content != null
                                    ? JSON.stringify(msg.content, null, 2)
                                    : "";
                              const hasToolCalls =
                                Array.isArray(msg.tool_calls) && msg.tool_calls.length > 0;
                              const hasThoughtSig = Boolean(msg.thoughtSignature);
                              const label =
                                typeof msg.name === "string" && msg.name
                                  ? `${msg.name}`
                                  : hasToolCalls
                                    ? `tool_calls × ${(msg.tool_calls as unknown[]).length}`
                                    : `msg #${idx + 1}`;
                              return (
                                <div
                                  key={idx}
                                  className="rounded-[8px] border border-[#E4D5B8] bg-[#FFFDF8]"
                                >
                                  <button
                                    type="button"
                                    onClick={() => setExpandedSpresetMsgIdx(open ? null : idx)}
                                    className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-[12.5px] cursor-pointer"
                                  >
                                    <div className="flex min-w-0 items-center gap-1.5">
                                      <span className="rounded bg-[#EAE0CE] px-2 py-0.5 font-mono text-[11.5px] uppercase text-[#4B3926]">
                                        {role}
                                      </span>
                                      <span className="truncate font-medium text-[#2F2418]">
                                        {label}
                                      </span>
                                      {hasToolCalls && (
                                        <span className="shrink-0 rounded bg-[#EEF1FA] px-2 py-0.5 font-mono text-[11.5px] text-[#38487E]">
                                          tool_calls
                                        </span>
                                      )}
                                      {hasThoughtSig && (
                                        <span className="shrink-0 rounded bg-[#F8E9E4] px-2 py-0.5 font-mono text-[11.5px] text-[#862D3A]">
                                          thoughtSig
                                        </span>
                                      )}
                                    </div>
                                    <span className="shrink-0 text-[12px] text-[#8A7557]">
                                      {contentStr.length} 字 {open ? "▲" : "▼"}
                                    </span>
                                  </button>
                                  {open && (
                                    <div className="border-t border-[#ECE0C8] bg-[#FAF5EA] p-3 space-y-2">
                                      {contentStr && (
                                        <pre className="max-h-72 overflow-auto whitespace-pre-wrap font-mono text-[12px] leading-relaxed text-[#3A2D1F]">
                                          {contentStr}
                                        </pre>
                                      )}
                                      {Boolean(hasToolCalls || hasThoughtSig || msg.tool_call_id) && (
                                        <pre className="max-h-52 overflow-auto whitespace-pre-wrap rounded border border-[#E2D4B7] bg-[#FFFDF8] p-2.5 font-mono text-[12px] leading-relaxed text-[#38487E]">
                                          {JSON.stringify(
                                            {
                                              ...(msg.tool_calls ? { tool_calls: msg.tool_calls } : {}),
                                              ...(msg.tool_call_id ? { tool_call_id: msg.tool_call_id } : {}),
                                              ...(msg.thoughtSignature
                                                ? { thoughtSignature: msg.thoughtSignature }
                                                : {}),
                                            },
                                            null,
                                            2,
                                          )}
                                        </pre>
                                      )}
                                    </div>
                                  )}
                                </div>
                              );
                            })}
                          </>
                        ) : (
                          previewTrace.messages.map((msg, idx) => {
                            const open = expandedTraceMsgIdx === idx;
                            return (
                              <div
                                key={idx}
                                className="rounded-[8px] border border-[#E4D5B8] bg-[#FFFDF8]"
                              >
                                <button
                                  type="button"
                                  onClick={() => setExpandedTraceMsgIdx(open ? null : idx)}
                                  className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-[12.5px] cursor-pointer"
                                >
                                  <div className="flex min-w-0 items-center gap-2">
                                    <span className="rounded bg-[#EAE0CE] px-2 py-0.5 font-mono text-[11.5px] uppercase text-[#4B3926]">
                                      {msg.role}
                                    </span>
                                    <span className="truncate font-medium text-[#2F2418]">
                                      {msg.source}
                                    </span>
                                  </div>
                                  <span className="shrink-0 text-[12px] text-[#8A7557]">
                                    {msg.content.length} 字 {open ? "▲" : "▼"}
                                  </span>
                                </button>
                                {open && (
                                  <pre className="max-h-72 overflow-auto whitespace-pre-wrap border-t border-[#ECE0C8] bg-[#FAF5EA] p-3 font-mono text-[12px] leading-relaxed text-[#3A2D1F]">
                                    {msg.content}
                                  </pre>
                                )}
                              </div>
                            );
                          })
                        )}
                      </div>
                    </>
                  );
                })()}
              </div>
            </div>
          ) : (
            <div className={`${cardBg} flex flex-1 items-center justify-center text-[13px] text-[#7D6A50]`}>
              点击「实时拼装预览」或发送一轮对话后，可在此检视实际发送的 Prompt 栈与世界书命中记录。
            </div>
          )}
        </div>
      )}

      {section === "updates" && (
        <TheaterUpdatesPanel
          cards={snapshot?.cards ?? []}
          worldbooks={worldbooks}
          presets={presets}
          subscriptions={snapshot?.subscriptions ?? []}
          onRefreshState={reloadAll}
          onNotice={setNotice}
        />
      )}
    </div>
  );
}
