import { commandBus, dispatchProtocolPayload } from "./commandBus";
import {
  WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD,
  WORLD_LAWS_MAX_PER_CARD,
  DEFAULT_INDEXTTS25_EMOTION_LABELS,
  DEFAULT_INDEXTTS25_EMOTION_PRESETS,
  hydrateDerivedSessionTurns,
  type TheaterIndexTts25Metadata,
} from "./theaterDomainHelpers";
import type {
  TheaterMemoryScope,
  TheaterVoiceBinding,
  TheaterPromptRole,
  TheaterRenderMode,
  TheaterLorebookEntry,
  TheaterRegexScript,
  TheaterPreset,
  TheaterWorldbook,
  TheaterLorebookHitTrace,
  TheaterPlayMode,
  TheaterBudgetTier,
  TheaterWorldLawItem,
  TheaterCardWorldLawsResponse,
  TheaterDistillCardWorldLawsResponse,
  TheaterSaveCardWorldLawsResponse,
  TheaterLedgerOp,
  TheaterLedgerQuantityState,
  TheaterLedgerResourceAccount,
  TheaterResourceLedgerSummary,
  TheaterGetResourceLedgerResponse,
  TheaterApplyLedgerOpResponse,
  WorldCuratedRule,
  TheaterPromptAssemblyTrace,
  TheaterCharacterCard,
  TheaterUserPersona,
  TheaterMemoryTable,
  TheaterMemoryTableUpdateMode,
  TheaterPersonaAnalyzerConfig,
  TheaterPersonaAnalyzerCancelResult,
  TheaterPersonaAnalyzerRunResult,
  TheaterPersonaDossierGroup,
  TheaterMindReviewAction,
  TheaterMindHistoryPage,
  TheaterMindReviewResult,
  TheaterUniversalTheme,
  TheaterUniversalStatusUpdateMode,
  TheaterNarrativePerspectiveMode,
  TheaterUniversalWorldState,
  TheaterChronicleEntry,
  TheaterCompactionSettings,
  TheaterInlineIllustration,
  Chatu8PresetSummary,
  TheaterDrawingConfig,
  ComfyWorkflowSummary,
  ComfyAutoMapSummary,
  ColabComfyConfig,
  ColabAccountUsage,
  ColabComfyStatusSnapshot,
  ComfyProbeResult,
  TheaterSession,
  TheaterModelProfile,
  TheaterAssetKind,
  TheaterPresetMergePolicy,
  TheaterAssetSubscription,
  TheaterDiscoveredUpdateSource,
  TheaterAssetUpdateCheckResult,
  TheaterAssetBackupEntry,
  TheaterCardLintReport,
  TheaterCardCopilotResponse,
  TheaterCardExportResult,
  TheaterCardWorkspaceSyncReport,
  TheaterCardGalleryScan,
  TheaterGalleryDownloadReport,
  TheaterStateSnapshot,
  TheaterPreparedRequestOverride,
  TheaterPreparedTurnResponse,
  TheaterSendTurnResponse,
  TheaterSlashExecuteResponse,
  TheaterExportJsonlResult,
  TheaterExportLightNovelResult,
  TheaterDraftCgPromptResponse,
  TheaterGenerateCgOptions,
  TheaterGenerateCgResponse,
  TheaterTtsVoicesResponse,
  TheaterSyncPingResponse,
  TheaterSyncStatusResponse,
  TheaterSyncReport,
} from "./theaterTypes";

export * from "./theaterTypes";
export * from "./theaterDomainHelpers";
function hydrateSessionEnvelope<T extends { session?: TheaterSession | null }>(res: T): T {
  if (!res || typeof res !== "object" || !res.session) return res;
  const hydrated = hydrateDerivedSessionTurns(res.session);
  return hydrated === res.session ? res : { ...res, session: hydrated };
}

function hydrateSlashResponse(res: TheaterSlashExecuteResponse): TheaterSlashExecuteResponse {
  if (!res || typeof res !== "object") return res;
  const hydratedSession = res.session ? hydrateDerivedSessionTurns(res.session) : res.session;
  const hydratedTurnResponse = res.turnResponse
    ? hydrateSessionEnvelope(res.turnResponse)
    : res.turnResponse;
  if (hydratedSession === res.session && hydratedTurnResponse === res.turnResponse) {
    return res;
  }
  return {
    ...res,
    session: hydratedSession,
    turnResponse: hydratedTurnResponse,
  };
}

function attachOverrideTelemetryToPreparedRequest(
  opts?: TheaterPreparedRequestOverride,
): Record<string, unknown> | null | undefined {
  if (!opts) return undefined;
  const hasScriptMs = typeof opts.scriptMs === "number" && Number.isFinite(opts.scriptMs);
  const hasSpresetMsgs = Array.isArray(opts.spresetMessages) && opts.spresetMessages.length > 0;
  if (!hasScriptMs && !hasSpresetMsgs) {
    return opts.preparedRequest;
  }
  return {
    ...(opts.preparedRequest ?? {}),
    ...(hasScriptMs ? { scriptMs: Math.max(0, Math.round(opts.scriptMs!)) } : {}),
    ...(hasSpresetMsgs ? { spresetMessages: opts.spresetMessages } : {}),
  };
}

export const theaterApi = {
  getState: (opts?: { slim?: boolean; activeCardId?: string | null }) =>
    commandBus.getTheaterState<TheaterStateSnapshot>(opts),
  getCard: async (cardId: string): Promise<TheaterCharacterCard> => {
    const res = await commandBus.getTheaterCard<
      { ok?: boolean; card?: TheaterCharacterCard } | TheaterCharacterCard
    >(cardId);
    if (res && typeof res === "object" && "card" in res && res.card) {
      return res.card;
    }
    if (res && typeof res === "object" && "id" in res && typeof res.id === "string") {
      return res as TheaterCharacterCard;
    }
    throw new Error(`Card not found: ${cardId}`);
  },
  getPreset: async (presetId: string): Promise<TheaterPreset> => {
    const res = await commandBus.getTheaterPreset<
      { ok?: boolean; preset?: TheaterPreset } | TheaterPreset
    >(presetId);
    const preset =
      res && typeof res === "object" && "preset" in res && res.preset
        ? res.preset
        : res && typeof res === "object" && "id" in res && typeof res.id === "string"
          ? (res as TheaterPreset)
          : null;
    if (!preset) {
      throw new Error(`Preset not found: ${presetId}`);
    }
    return {
      ...preset,
      slim: false,
      promptCount: preset.promptCount ?? preset.prompts?.length ?? 0,
      regexCount: preset.regexCount ?? preset.regexScripts?.length ?? 0,
      helperScriptCount: preset.helperScriptCount ?? preset.tavernHelperScripts?.length ?? 0,
    };
  },
  getWorldbook: async (worldbookId: string): Promise<TheaterWorldbook> => {
    const res = await commandBus.getTheaterWorldbook<
      { ok?: boolean; worldbook?: TheaterWorldbook } | TheaterWorldbook
    >(worldbookId);
    const wb =
      res && typeof res === "object" && "worldbook" in res && res.worldbook
        ? res.worldbook
        : res && typeof res === "object" && "id" in res && typeof res.id === "string"
          ? (res as TheaterWorldbook)
          : null;
    if (!wb) {
      throw new Error(`Worldbook not found: ${worldbookId}`);
    }
    return {
      ...wb,
      slim: false,
      entryCount: wb.entryCount ?? wb.entries?.length ?? 0,
    };
  },
  getSession: (id: string) =>
    commandBus.getTheaterSession<TheaterSession>(id).then(hydrateDerivedSessionTurns),
  importCard: (contentBase64: string) =>
    commandBus.importTheaterCard<TheaterCharacterCard>(contentBase64),
  deleteCard: (cardId: string) => commandBus.deleteTheaterCard(cardId),
  createSession: (cardId: string, title?: string, greetingIndex?: number) =>
    commandBus
      .createTheaterSession<TheaterSession>(cardId, title, greetingIndex)
      .then(hydrateDerivedSessionTurns),
  deleteSession: (sessionId: string) => commandBus.deleteTheaterSession(sessionId),
  updateSettings: (
    sessionId: string,
    opts: {
      memoryScope?: TheaterMemoryScope;
      flowbackOptIn?: boolean;
      presetId?: string | null;
      worldbookIds?: string[];
      providerOverride?: string | null;
      modelOverride?: string | null;
      personaId?: string | null;
      userNameOverride?: string | null;
      authorNote?: string;
      authorNoteDepth?: number;
      authorNoteRole?: TheaterPromptRole;
      sceneConstraints?: string[];
      storySummary?: string;
      compaction?: TheaterCompactionSettings;
      streamOutput?: boolean;
      drawing?: TheaterDrawingConfig;
      playMode?: TheaterPlayMode;
      budgetTier?: TheaterBudgetTier;
      title?: string;
    },
  ) =>
    commandBus
      .updateTheaterSettings<TheaterSession>(sessionId, opts)
      .then(hydrateDerivedSessionTurns),
  savePersona: (persona: TheaterUserPersona) =>
    commandBus.saveTheaterPersona<TheaterUserPersona>(persona),
  deletePersona: (personaId: string) => commandBus.deleteTheaterPersona(personaId),
  setDefaultPersona: (personaId: string) => commandBus.setDefaultTheaterPersona(personaId),
  summarizeSession: (sessionId: string) =>
    commandBus
      .summarizeTheaterSession<{ session: TheaterSession; summary: string }>(sessionId)
      .then(hydrateSessionEnvelope),
  archiveBatch: (sessionId: string, opts?: { batchSize?: number; keepRecent?: number }) =>
    commandBus
      .archiveTheaterBatch<{ session: TheaterSession; entry: TheaterChronicleEntry }>(
        sessionId,
        opts,
      )
      .then(hydrateSessionEnvelope),
  consolidateChronicles: (sessionId: string) =>
    commandBus
      .consolidateTheaterChronicles<{
        session: TheaterSession;
        entry: TheaterChronicleEntry;
        replacedCount: number;
      }>(sessionId)
      .then(hydrateSessionEnvelope),
  updateChronicle: (
    sessionId: string,
    chronicleId: string,
    opts: { title?: string; content?: string; hideCoveredTurns?: boolean; enabled?: boolean },
  ) =>
    commandBus
      .updateTheaterChronicle<TheaterSession>(sessionId, chronicleId, opts)
      .then(hydrateDerivedSessionTurns),
  deleteChronicle: (sessionId: string, chronicleId: string) =>
    commandBus
      .deleteTheaterChronicle<TheaterSession>(sessionId, chronicleId)
      .then(hydrateDerivedSessionTurns),
  promoteChronicleToWorldbook: (
    sessionId: string,
    chronicleId: string,
    opts?: { entryName?: string; keys?: string[] },
  ) =>
    commandBus
      .promoteTheaterChronicleToWorldbook<{
        session: TheaterSession;
        worldbook: TheaterWorldbook;
        entry: TheaterLorebookEntry;
      }>(sessionId, chronicleId, opts)
      .then(hydrateSessionEnvelope),
  savePreset: (preset: TheaterPreset) => commandBus.saveTheaterPreset<TheaterPreset>(preset),
  deletePreset: (presetId: string) => commandBus.deleteTheaterPreset(presetId),
  setActivePreset: (presetId: string) => commandBus.setActiveTheaterPreset(presetId),
  importPreset: (contentJson: string, name?: string) =>
    commandBus.importTheaterPreset<TheaterPreset>(contentJson, name),
  exportPresetJson: (presetId: string) => commandBus.exportTheaterPresetJson(presetId),
  saveWorldbook: (worldbook: TheaterWorldbook) =>
    commandBus.saveTheaterWorldbook<TheaterWorldbook>(worldbook),
  deleteWorldbook: (worldbookId: string) => commandBus.deleteTheaterWorldbook(worldbookId),
  importWorldbook: (contentJson: string, name?: string) =>
    commandBus.importTheaterWorldbook<TheaterWorldbook>(contentJson, name),
  exportWorldbook: (worldbookId: string) => commandBus.exportTheaterWorldbook(worldbookId),
  testWorldbook: (worldbookId: string, sampleText: string) =>
    commandBus.testTheaterWorldbook<TheaterLorebookHitTrace[]>(worldbookId, sampleText),
  updateCardLorebook: (cardId: string, entries: TheaterLorebookEntry[]) =>
    commandBus.updateTheaterCardLorebook<TheaterCharacterCard>(cardId, entries),
  updateCardRegex: (cardId: string, scripts: TheaterRegexScript[]) =>
    commandBus.updateTheaterCardRegex<TheaterCharacterCard>(cardId, scripts),
  saveRegexScript: (script: TheaterRegexScript) =>
    commandBus.saveTheaterRegexScript<TheaterRegexScript>(script),
  deleteRegexScript: (scriptId: string) => commandBus.deleteTheaterRegexScript(scriptId),
  saveModelProfile: (profile: TheaterModelProfile) =>
    commandBus.saveTheaterModelProfile<TheaterModelProfile>(profile),
  deleteModelProfile: (profileId: string) => commandBus.deleteTheaterModelProfile(profileId),
  previewPrompt: (sessionId: string, text: string) =>
    commandBus.previewTheaterPrompt<TheaterPromptAssemblyTrace>(sessionId, text),
  updateCardVoice: (cardId: string, voiceBinding: TheaterVoiceBinding | null) =>
    commandBus.updateTheaterCardVoice<TheaterCharacterCard>(cardId, voiceBinding),
  setCardRenderMode: (cardId: string, renderMode: TheaterRenderMode) =>
    commandBus.setTheaterCardRenderMode<{
      cardId: string;
      renderMode: TheaterRenderMode;
      cardRenderModePrefs: Record<string, TheaterRenderMode>;
    }>(cardId, renderMode),
  setCardPresetPref: (cardId: string, presetId: string | null) =>
    commandBus.setTheaterCardPresetPref<{
      cardId?: string;
      presetId?: string | null;
      cardPresetPrefs?: Record<string, string>;
    }>(cardId, presetId),
  setCardPersonaPref: async (params: {
    cardId: string;
    personaId?: string | null;
    userNameOverride?: string | null;
    clear?: boolean;
    applyToSessionId?: string | null;
  }): Promise<{
    ok?: boolean;
    cardId: string;
    personaId?: string | null;
    userNameOverride?: string | null;
    cardPersonaPrefs?: Record<
      string,
      string | { personaId?: string | null; userNameOverride?: string | null } | null | undefined
    >;
    session?: TheaterSession | null;
  }> => {
    const res = await commandBus.theaterSetCardPersonaPref<{
      ok?: boolean;
      cardId: string;
      personaId?: string | null;
      userNameOverride?: string | null;
      cardPersonaPrefs?: Record<
        string,
        string | { personaId?: string | null; userNameOverride?: string | null } | null | undefined
      >;
      session?: TheaterSession | null;
    }>(params);
    if (res && typeof res === "object" && res.session) {
      return { ...res, session: hydrateDerivedSessionTurns(res.session) };
    }
    return res;
  },
  updateWorldInference: async (params: {
    sessionId: string;
    enabled: boolean;
  }): Promise<{ ok: boolean; session?: TheaterSession; worldInferenceEnabled: boolean }> => {
    const raw = await commandBus.theaterUpdateWorldInference<
      | { ok?: boolean; session?: TheaterSession; worldInferenceEnabled?: boolean }
      | TheaterSession
    >(params);
    if (raw && typeof raw === "object" && "session" in raw && raw.session) {
      const hydrated = hydrateDerivedSessionTurns(raw.session);
      return {
        ok: raw.ok ?? true,
        session: hydrated,
        worldInferenceEnabled:
          typeof raw.worldInferenceEnabled === "boolean"
            ? raw.worldInferenceEnabled
            : Boolean(hydrated.worldInferenceEnabled),
      };
    }
    if (raw && typeof raw === "object" && "id" in raw && "cardId" in raw) {
      const hydrated = hydrateDerivedSessionTurns(raw as TheaterSession);
      return {
        ok: true,
        session: hydrated,
        worldInferenceEnabled: Boolean(hydrated.worldInferenceEnabled),
      };
    }
    const obj = raw as { ok?: boolean; worldInferenceEnabled?: boolean } | null | undefined;
    return {
      ok: obj?.ok ?? true,
      worldInferenceEnabled:
        typeof obj?.worldInferenceEnabled === "boolean"
          ? obj.worldInferenceEnabled
          : params.enabled,
    };
  },
  setCardWorldRules: (params: { cardId: string; rules: WorldCuratedRule[] }) =>
    commandBus.theaterSetCardWorldRules<{
      ok?: boolean;
      cardId: string;
      rules: WorldCuratedRule[];
      cardWorldInferenceRules?: Record<string, WorldCuratedRule[]>;
    }>({
      cardId: params.cardId,
      rules: params.rules.slice(0, WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD),
    }),
  getCardWorldLaws: (
    cardId: string,
    opts?: { sessionId?: string | null; budgetTier?: TheaterBudgetTier | null },
  ) => commandBus.theaterGetCardWorldLaws<TheaterCardWorldLawsResponse>(cardId, opts),
  distillCardWorldLaws: (params: {
    cardId: string;
    sessionId?: string | null;
    forceRefresh?: boolean;
    budgetTier?: TheaterBudgetTier | null;
  }) => commandBus.theaterDistillCardWorldLaws<TheaterDistillCardWorldLawsResponse>(params),
  saveCardWorldLaws: (params: { cardId: string; laws: TheaterWorldLawItem[] }) =>
    commandBus.theaterSaveCardWorldLaws<TheaterSaveCardWorldLawsResponse>({
      cardId: params.cardId,
      laws: params.laws.slice(0, WORLD_LAWS_MAX_PER_CARD),
    }),
  getResourceLedger: (sessionId: string) =>
    commandBus.theaterGetResourceLedger<TheaterGetResourceLedgerResponse>(sessionId),
  applyLedgerOp: (params: {
    sessionId: string;
    receiptId: string;
    op: TheaterLedgerOp;
    note?: string;
  }) =>
    commandBus
      .theaterApplyLedgerOp<TheaterApplyLedgerOpResponse>(params)
      .then(hydrateSessionEnvelope),
  upsertResourceAccount: (params: {
    sessionId: string;
    accountId?: string;
    label: string;
    unit: string;
    balance: number | TheaterLedgerQuantityState | null;
    scale?: number;
    ownerActorId?: string | null;
    shortageThreshold?: number | null;
  }) =>
    commandBus
      .upsertTheaterResourceAccount<{
        ok: boolean;
        applied?: boolean;
        account?: TheaterLedgerResourceAccount;
        summary?: TheaterResourceLedgerSummary;
        session?: TheaterSession;
      }>(params)
      .then(hydrateSessionEnvelope),
  setTypographyGuide: (enabled: boolean) =>
    commandBus.setTheaterTypographyGuide<{ injectTypographyGuide: boolean }>(enabled),
  acquireAudioLease: () => commandBus.manageTheaterAudioLease("acquire"),
  releaseAudioLease: (token: number) => commandBus.manageTheaterAudioLease("release", token),
  getTtsVoices: async (): Promise<TheaterTtsVoicesResponse> => {
    const fallback: TheaterTtsVoicesResponse = {
      ok: true,
      providerId: "kokoro-zh-native",
      ready: true,
      bundleDir: null,
      error: null,
      defaultNarratorVoice: "zf_001",
      defaultDialogueVoice: "zf_003",
      curatedPresets: [
        { id: "narrator_clear", label: "清润旁白", group: "narration", expr: "zf_001" },
        { id: "narrator_warm", label: "温润叙事", group: "narration", expr: "zf_002*0.6+zf_008*0.4" },
        { id: "narrator_calm_m", label: "沉稳男声", group: "narration", expr: "zm_010" },
        { id: "dialogue_gentle", label: "温柔少女", group: "dialogue", expr: "zf_003" },
        { id: "dialogue_cool", label: "清冷御姐", group: "dialogue", expr: "zf_004*0.65+zf_008*0.35" },
        { id: "dialogue_sweet", label: "软甜轻语", group: "dialogue", expr: "zf_003*0.7+zf_005*0.3" },
        { id: "dialogue_youth_m", label: "清朗少年", group: "dialogue", expr: "zm_009*0.6+zm_011*0.4" },
      ],
      voices: ["zf_001", "zf_002", "zf_003", "zf_004", "zf_005", "zf_008", "zm_009", "zm_010", "zm_011"],
    };
    try {
      const raw = await commandBus.getTheaterTtsVoices<Partial<TheaterTtsVoicesResponse> | null>();
      if (!raw || typeof raw !== "object" || (!raw.providerId && !raw.remoteProxy)) {
        return fallback;
      }
      const isRemoteProxy = Boolean(raw.remoteProxy);
      const isReady = typeof raw.ready === "boolean" ? raw.ready : true;
      const rawIndex = raw.indexTts25;
      const normalizedIndex: TheaterIndexTts25Metadata | undefined =
        rawIndex && typeof rawIndex === "object"
          ? {
              providerId: rawIndex.providerId || "indextts25-native",
              ready: Boolean(rawIndex.ready),
              bundleDir: rawIndex.bundleDir ?? null,
              defaultRefAudioPath: rawIndex.defaultRefAudioPath ?? null,
              sampleRefAudios: Array.isArray(rawIndex.sampleRefAudios)
                ? rawIndex.sampleRefAudios
                : [],
              emotionLabels:
                Array.isArray(rawIndex.emotionLabels) && rawIndex.emotionLabels.length === 8
                  ? rawIndex.emotionLabels
                  : DEFAULT_INDEXTTS25_EMOTION_LABELS,
              emotionPresets:
                Array.isArray(rawIndex.emotionPresets) && rawIndex.emotionPresets.length > 0
                  ? rawIndex.emotionPresets
                  : DEFAULT_INDEXTTS25_EMOTION_PRESETS,
            }
          : undefined;
      return {
        ok: raw.ok ?? true,
        providerId: raw.providerId || fallback.providerId,
        ready: isReady,
        ...(isRemoteProxy ? { remoteProxy: true } : {}),
        ...(typeof raw.pcOnline === "boolean" ? { pcOnline: raw.pcOnline } : {}),
        bundleDir: raw.bundleDir ?? null,
        error: raw.error ?? null,
        defaultNarratorVoice: raw.defaultNarratorVoice || fallback.defaultNarratorVoice,
        defaultDialogueVoice: raw.defaultDialogueVoice || fallback.defaultDialogueVoice,
        curatedPresets:
          Array.isArray(raw.curatedPresets) && raw.curatedPresets.length > 0
            ? raw.curatedPresets
            : isRemoteProxy && !isReady
              ? []
              : fallback.curatedPresets,
        voices:
          Array.isArray(raw.voices) && raw.voices.length > 0
            ? raw.voices
            : isRemoteProxy && !isReady
              ? []
              : fallback.voices,
        indexTts25: normalizedIndex,
      };
    } catch {
      return fallback;
    }
  },
  rewind: (sessionId: string, keepTurns: number) =>
    commandBus
      .rewindTheaterSession<TheaterSession>(sessionId, keepTurns)
      .then(hydrateDerivedSessionTurns),
  getPresetStorage: (presetId: string) => commandBus.getTheaterPresetStorage(presetId),
  setPresetStorage: (presetId: string, entries: Record<string, string>) =>
    commandBus.setTheaterPresetStorage(presetId, entries),
  prepareTurn: (params: {
    sessionId: string;
    mode?: "normal" | "regenerate" | "continue";
    text?: string;
    parentNodeId?: string | null;
    nodeId?: string | null;
    guidedInstruction?: string | null;
    attachments?: string[];
    extraD0Injections?: string[];
  }) => commandBus.prepareTheaterTurn<TheaterPreparedTurnResponse>(params),
  finalizeTurn: (params: {
    pendingToken: string;
    processedText: string;
    storageMutations?: Record<string, string | null>;
    scriptMs?: number;
  }) =>
    (typeof params.scriptMs === "number" && Number.isFinite(params.scriptMs)
      ? dispatchProtocolPayload<TheaterSendTurnResponse>("runtime.elaina", "settings_write", {
          action: "theater_finalize_turn",
          pending_token: params.pendingToken,
          processed_text: params.processedText,
          ...(params.storageMutations && Object.keys(params.storageMutations).length > 0
            ? { storage_mutations: params.storageMutations }
            : {}),
          script_ms: Math.max(0, Math.round(params.scriptMs)),
        })
      : commandBus.finalizeTheaterTurn<TheaterSendTurnResponse>(params)
    ).then(hydrateSessionEnvelope),
  sendTurn: (
    sessionId: string,
    text: string,
    parentNodeId?: string | null,
    guidedInstruction?: string | null,
    opts?: TheaterPreparedRequestOverride & {
      attachments?: string[];
      extraD0Injections?: string[];
    },
  ) =>
    commandBus
      .sendTheaterTurn<TheaterSendTurnResponse>(
        sessionId,
        text,
        parentNodeId,
        guidedInstruction,
        opts
          ? {
              ...opts,
              preparedRequest: attachOverrideTelemetryToPreparedRequest(opts),
            }
          : undefined,
      )
      .then(hydrateSessionEnvelope),
  impersonate: (sessionId: string, hint?: string | null) =>
    commandBus.impersonateTheaterReply<{ draft: string }>(sessionId, hint),
  generateSparks: (
    sessionId: string,
    opts?: { nodeId?: string | null; styleHint?: string | null },
  ) =>
    commandBus
      .generateTheaterSparks<{
        sparks: string[];
        modelUsed: string;
        session: TheaterSession;
      }>(sessionId, opts)
      .then(hydrateSessionEnvelope),
  updateMemoryTables: (
    sessionId: string,
    opts: {
      tables?: TheaterMemoryTable[];
      enabled?: boolean;
      autoExtract?: boolean;
      updateMode?: TheaterMemoryTableUpdateMode;
      initDefault?: boolean;
      upgradeTemplate?: boolean;
    },
  ) =>
    commandBus
      .updateTheaterMemoryTables<TheaterSession>(sessionId, opts)
      .then(hydrateDerivedSessionTurns),
  saveSubscription: (subscription: TheaterAssetSubscription) =>
    commandBus.saveTheaterSubscription<TheaterAssetSubscription>(subscription),
  deleteSubscription: (subscriptionId: string) =>
    commandBus.deleteTheaterSubscription(subscriptionId),
  checkSubscriptions: (subscriptionId?: string) =>
    commandBus.checkTheaterSubscriptions<TheaterAssetUpdateCheckResult[]>(subscriptionId),
  discoverUpdateSources: async (): Promise<{ items: TheaterDiscoveredUpdateSource[] }> => {
    try {
      const res = await dispatchProtocolPayload<{ items?: TheaterDiscoveredUpdateSource[] }>(
        "runtime.elaina",
        "settings_write",
        { action: "theater_discover_update_sources" },
      );
      return { items: Array.isArray(res?.items) ? res.items : [] };
    } catch {
      const res = await dispatchProtocolPayload<{ items?: TheaterDiscoveredUpdateSource[] }>(
        "runtime.elaina",
        "settings_read",
        { scope: "theater_discover_update_sources" },
      );
      return { items: Array.isArray(res?.items) ? res.items : [] };
    }
  },
  applySubscription: (
    subscriptionId: string,
    opts?: { selectedKinds?: TheaterAssetKind[]; mergePolicy?: TheaterPresetMergePolicy },
  ) =>
    commandBus.applyTheaterSubscription<{
      subscription: TheaterAssetSubscription;
      appliedSummary: string[];
      backupIds: string[];
      snapshot: TheaterStateSnapshot;
    }>(subscriptionId, opts),
  listAssetBackups: (assetKind: TheaterAssetKind, targetId: string) =>
    commandBus.listTheaterAssetBackups<TheaterAssetBackupEntry[]>(assetKind, targetId),
  rollbackAsset: (assetKind: TheaterAssetKind, targetId: string, backupId: string) =>
    commandBus.rollbackTheaterAsset<{
      restoredVersion: string;
      backupId: string;
      snapshot: TheaterStateSnapshot;
    }>(assetKind, targetId, backupId),
  refreshMemoryTables: (sessionId: string) =>
    commandBus
      .refreshTheaterMemoryTables<{ session: TheaterSession; appliedOps: number }>(sessionId)
      .then(hydrateSessionEnvelope),
  updatePersonaAnalyzer: (payload: {
    sessionId: string;
    enabled?: boolean;
    config?: TheaterPersonaAnalyzerConfig;
    initDefault?: boolean;
    templateId?: string;
    importRubyJson?: string;
  }) =>
    commandBus
      .updateTheaterPersonaAnalyzer<{ ok: boolean; session: TheaterSession }>(payload)
      .then(hydrateSessionEnvelope),
  runPersonaAnalyzer: (payload: { sessionId: string; taskId?: string }) =>
    commandBus
      .runTheaterPersonaAnalyzer<TheaterPersonaAnalyzerRunResult>(payload)
      .then(hydrateSessionEnvelope),
  cancelPersonaAnalyzer: (sessionId: string) =>
    commandBus.cancelTheaterPersonaAnalyzer<TheaterPersonaAnalyzerCancelResult>(sessionId),
  rubyRead: (sessionId: string, key: string, nodeId?: string | null) =>
    commandBus.rubyReadTheater<{ found: boolean; key: string; content: string }>(
      sessionId,
      key,
      nodeId,
    ),
  rubyRun: (sessionId: string, task: string, nodeId?: string | null) =>
    commandBus
      .rubyRunTheater<{
        ok: boolean;
        key: string;
        content: string;
        error?: string;
        session?: TheaterSession;
      }>(sessionId, task, nodeId)
      .then(hydrateSessionEnvelope),
  updatePersonaDossierEntry: (payload: {
    sessionId: string;
    entryId: string;
    title?: string;
    content?: string;
    group?: TheaterPersonaDossierGroup;
    enabled?: boolean;
    constant?: boolean;
    extraKeys?: string[];
    delete?: boolean;
  }) =>
    commandBus
      .updateTheaterPersonaDossierEntry<{ ok: boolean; session: TheaterSession }>(payload)
      .then(hydrateSessionEnvelope),
  getMindHistory: (params: {
    sessionId: string;
    leafId?: string;
    actorId?: string;
    directorMode?: boolean;
    cursor?: number;
    limit?: number;
  }) => commandBus.theaterGetMindHistory<TheaterMindHistoryPage>(params),
  reviewMindChange: (params: {
    sessionId: string;
    leafId?: string;
    actorId: string;
    expectedRevision: number;
    targetId: string;
    action: TheaterMindReviewAction;
    editedText?: string;
    reason?: string;
  }) => commandBus.theaterReviewMindChange<TheaterMindReviewResult>(params),
  updateUniversalStatus: async (payload: {
    sessionId: string;
    enabled?: boolean;
    theme?: TheaterUniversalTheme;
    updateMode?: TheaterUniversalStatusUpdateMode;
    providerOverride?: string | null;
    modelOverride?: string | null;
    injectD2Projection?: boolean;
    customMapImagePath?: string | null;
    perspectiveMode?: TheaterNarrativePerspectiveMode;
    stateOverride?: TheaterUniversalWorldState;
    nodeId?: string | null;
  }): Promise<{ ok: boolean; session: TheaterSession }> => {
    const raw = await commandBus.updateTheaterUniversalStatus<
      { ok?: boolean; session?: TheaterSession } | TheaterSession
    >(payload);
    if (raw && typeof raw === "object" && "session" in raw && raw.session) {
      return { ok: raw.ok ?? true, session: hydrateDerivedSessionTurns(raw.session) };
    }
    return { ok: true, session: hydrateDerivedSessionTurns(raw as TheaterSession) };
  },
  runUniversalStatus: async (payload: {
    sessionId: string;
    nodeId?: string | null;
  }): Promise<{
    ok: boolean;
    session?: TheaterSession;
    worldState?: TheaterUniversalWorldState | null;
    error?: string | null;
  }> => {
    const raw = await commandBus.runTheaterUniversalStatus<{
      ok?: boolean;
      session?: TheaterSession;
      worldState?: TheaterUniversalWorldState | null;
      state?: TheaterUniversalWorldState | null;
      error?: string | null;
    }>(payload);
    return {
      ok: raw?.ok ?? true,
      session: raw?.session ? hydrateDerivedSessionTurns(raw.session) : undefined,
      worldState: raw?.worldState ?? raw?.state ?? null,
      error: raw?.error ?? null,
    };
  },
  getSyncStatus: () => commandBus.getTheaterSyncStatus<TheaterSyncStatusResponse>(),
  pingSyncPeer: async (opts?: {
    lanUrl?: string;
    lanToken?: string;
  }): Promise<TheaterSyncPingResponse> => {
    try {
      const raw = await commandBus.pingTheaterSyncPeer<
        (Partial<TheaterSyncPingResponse> & {
          remote_tts?: boolean;
          device_name?: string | null;
        }) | null
      >(opts);
      if (!raw || typeof raw !== "object") {
        return { ok: false, online: false, paired: false, remoteTts: false };
      }
      return {
        ok: raw.ok ?? true,
        online: Boolean(raw.online),
        paired: Boolean(raw.paired),
        remoteTts: Boolean(raw.remoteTts ?? raw.remote_tts),
        deviceName: raw.deviceName ?? raw.device_name ?? null,
        error: raw.error ?? null,
      };
    } catch (err) {
      return {
        ok: false,
        online: false,
        paired: false,
        remoteTts: false,
        error: err instanceof Error ? err.message : String(err),
      };
    }
  },
  updateSyncConfig: (patch: {
    lanEnabled?: boolean;
    lanPort?: number;
    lanUrl?: string;
    lanToken?: string;
    regenerateToken?: boolean;
    webdavEnabled?: boolean;
    webdavUrl?: string;
    webdavUsername?: string;
    webdavPassword?: string;
    syncApiKeys?: boolean;
    autoSyncOnFinish?: boolean;
  }) => commandBus.updateTheaterSyncConfig<TheaterSyncStatusResponse>(patch),
  syncNow: (payload: {
    target: "lan" | "webdav";
    lanUrl?: string;
    pairingToken?: string;
    includeAvatars?: boolean;
    includeApiKeys?: boolean;
  }) => commandBus.runTheaterSyncNow<TheaterSyncReport>(payload),
  saveCard: (card: TheaterCharacterCard, avatarBase64?: string | null) =>
    commandBus.saveTheaterCard<TheaterCharacterCard>(card, avatarBase64),
  duplicateCard: (cardId: string, newName?: string | null) =>
    commandBus.duplicateTheaterCard<TheaterCharacterCard>(cardId, newName),
  lintCard: (card: TheaterCharacterCard) =>
    commandBus.lintTheaterCard<TheaterCardLintReport>(card),
  exportCard: (card: TheaterCharacterCard, format: "png" | "json_v3" | "json_v2") =>
    commandBus.exportTheaterCard<TheaterCardExportResult>(card, format),
  copilotChat: (params: {
    card: TheaterCharacterCard;
    history: Array<{ role: "user" | "assistant"; content: string }>;
    message: string;
    materialExcerpt?: string | null;
    providerOverride?: string | null;
    modelOverride?: string | null;
  }) => commandBus.chatTheaterCardCopilot<TheaterCardCopilotResponse>(params),
  generateCardCover: (cardId: string, prompt: string) =>
    commandBus.generateTheaterCardCover<{ card: TheaterCharacterCard; avatarPath: string }>(
      cardId,
      prompt,
    ),
  exportCardWorkspace: (card: TheaterCharacterCard, directory: string) =>
    commandBus.exportTheaterCardWorkspace<TheaterCardWorkspaceSyncReport>(card, directory),
  importCardWorkspace: (directory: string, cardId?: string | null) =>
    commandBus.importTheaterCardWorkspace<TheaterCharacterCard>(directory, cardId),
  editNode: (
    sessionId: string,
    nodeId: string,
    opts: { userInput?: string; displayText?: string; greetingIndex?: number },
  ) =>
    commandBus
      .editTheaterNode<TheaterSession>(sessionId, nodeId, opts)
      .then(hydrateDerivedSessionTurns),
  selectNode: (sessionId: string, nodeId: string, followLatestDescendant = true) =>
    commandBus
      .selectTheaterNode<TheaterSession>(sessionId, nodeId, followLatestDescendant)
      .then(hydrateDerivedSessionTurns),
  deleteNode: (sessionId: string, nodeId: string, mode: "prune" | "single" = "prune") =>
    commandBus
      .deleteTheaterNode<TheaterSession>(sessionId, nodeId, mode)
      .then(hydrateDerivedSessionTurns),
  forkSession: (sessionId: string, nodeId: string, title?: string | null) =>
    commandBus
      .forkTheaterSession<TheaterSession>(sessionId, nodeId, title)
      .then(hydrateDerivedSessionTurns),
  exportSessionJsonl: (sessionId: string) =>
    commandBus.exportTheaterSessionJsonl<TheaterExportJsonlResult>(sessionId),
  importSessionJsonl: (cardId: string, jsonlContent: string, title?: string | null) =>
    commandBus
      .importTheaterSessionJsonl<TheaterSession>(cardId, jsonlContent, title)
      .then(hydrateDerivedSessionTurns),
  exportSessionLightNovel: (sessionId: string, format: "markdown" | "html" = "markdown") =>
    commandBus.exportTheaterSessionLightNovel<TheaterExportLightNovelResult>(sessionId, format),
  updateSessionCast: (
    sessionId: string,
    payload: { guestCardIds?: string[]; speakerVoiceMap?: Record<string, string> },
  ) =>
    commandBus
      .updateTheaterSessionCast<TheaterSession>(sessionId, payload)
      .then(hydrateDerivedSessionTurns),
  regenerateNode: (
    sessionId: string,
    nodeId: string,
    opts?: TheaterPreparedRequestOverride & {
      guidedInstruction?: string | null;
    },
  ) =>
    commandBus
      .regenerateTheaterNode<TheaterSendTurnResponse>(
        sessionId,
        nodeId,
        opts
          ? {
              ...opts,
              preparedRequest: attachOverrideTelemetryToPreparedRequest(opts),
            }
          : undefined,
      )
      .then(hydrateSessionEnvelope),
  continueNode: (
    sessionId: string,
    nodeId: string,
    opts?: TheaterPreparedRequestOverride & {
      guidedInstruction?: string | null;
    },
  ) =>
    commandBus
      .continueTheaterNode<TheaterSendTurnResponse>(
        sessionId,
        nodeId,
        opts
          ? {
              ...opts,
              preparedRequest: attachOverrideTelemetryToPreparedRequest(opts),
            }
          : undefined,
      )
      .then(hydrateSessionEnvelope),
  cancelTurn: (sessionId: string) =>
    commandBus.cancelTheaterTurn(sessionId),
  updateStatData: (
    sessionId: string,
    statData: Record<string, unknown>,
    opts?: { nodeId?: string | null; merge?: boolean },
  ) =>
    commandBus
      .updateTheaterStatData<TheaterSession>(sessionId, statData, opts)
      .then(hydrateDerivedSessionTurns),
  flushCatalog: () => commandBus.flushTheaterCatalog(),
  bridgeVariablesBatch: (sessionId: string, ops: Array<Record<string, unknown>>) =>
    commandBus
      .theaterBridgeVariablesBatch<{
        session: TheaterSession;
        globalVars: Record<string, string>;
        charVars: Record<string, string>;
        activeStatData: Record<string, unknown>;
        mutated: boolean;
        results: unknown[];
      }>(sessionId, ops)
      .then(hydrateSessionEnvelope),
  bridgeMessagesBatch: (sessionId: string, ops: Array<Record<string, unknown>>) =>
    commandBus
      .theaterBridgeMessagesBatch<{
        session: TheaterSession;
        messages: unknown[];
        lastMessageId: number;
        mutated: boolean;
        results: unknown[];
      }>(sessionId, ops)
      .then(hydrateSessionEnvelope),
  bridgeLorebookBatch: (sessionId: string, ops: Array<Record<string, unknown>>) =>
    commandBus
      .theaterBridgeLorebookBatch<{
        worldbooks: TheaterWorldbook[];
        cardLorebook: TheaterLorebookEntry[];
        session: TheaterSession;
        mutated: boolean;
        results: unknown[];
      }>(sessionId, ops)
      .then(hydrateSessionEnvelope),
  bridgeGenerateRaw: (sessionId: string, options: Record<string, unknown>) =>
    commandBus.theaterBridgeGenerateRaw<{
      text: string;
      model?: string;
    }>(sessionId, options),
  bridgeUpdatePreset: (
    sessionId: string,
    presetName: string | undefined,
    preset: Record<string, unknown>,
  ) =>
    commandBus.theaterBridgeUpdatePreset<{
      ok: boolean;
      mutated: boolean;
      preset: TheaterPreset;
    }>(sessionId, presetName, preset),
  bridgeUpdateRegexes: (
    sessionId: string,
    regexes: Array<Record<string, unknown>>,
  ) =>
    commandBus.theaterBridgeUpdateRegexes<{
      ok: boolean;
      mutated: boolean;
      card?: TheaterCharacterCard | null;
      preset?: TheaterPreset | null;
      globalRegexScripts?: TheaterRegexScript[];
    }>(sessionId, regexes),
  executeSlash: (sessionId: string, command: string, executeGeneration = false) =>
    commandBus
      .executeTheaterSlash<TheaterSlashExecuteResponse>(
        sessionId,
        command,
        executeGeneration,
      )
      .then(hydrateSlashResponse),
  draftCgPrompt: (
    sessionId: string,
    turnId: string,
    opts?: {
      promptTemplate?: string;
      stylePrefix?: string;
      customDistillPrompt?: string;
    },
  ) => commandBus.draftTheaterCgPrompt<TheaterDraftCgPromptResponse>(sessionId, turnId, opts),
  generateCg: (sessionId: string, turnId: string, opts?: TheaterGenerateCgOptions) =>
    commandBus.generateTheaterCg<TheaterGenerateCgResponse>(sessionId, turnId, opts),
  listComfyWorkflows: () =>
    commandBus.listTheaterComfyWorkflows<{ workflows: ComfyWorkflowSummary[] }>(),
  importComfyWorkflow: (payload: {
    name: string;
    description?: string;
    rawJson?: string;
    starterTemplate?: "anima3";
    workflowId?: string;
    autoMap?: boolean;
  }) =>
    commandBus.importTheaterComfyWorkflow<{
      workflow: ComfyWorkflowSummary;
      autoMapSummary: ComfyAutoMapSummary;
    }>(payload),
  deleteComfyWorkflow: (workflowId: string) =>
    commandBus.deleteTheaterComfyWorkflow<{ deleted: boolean }>(workflowId),
  probeComfyUi: (payload: { provider?: string; baseUrl?: string }) =>
    commandBus.probeTheaterComfyUi<ComfyProbeResult>(payload),
  listChatu8Presets: () =>
    commandBus.listTheaterChatu8Presets<{ presets: Chatu8PresetSummary[] }>(),
  importChatu8Preset: (payload: { rawJson: string; name?: string; presetId?: string }) =>
    commandBus.importTheaterChatu8Preset<{ preset: Chatu8PresetSummary }>(payload),
  deleteChatu8Preset: (presetId: string) =>
    commandBus.deleteTheaterChatu8Preset<{ deleted: boolean }>(presetId),
  planInlineIllustrations: (
    sessionId: string,
    turnId: string,
    opts?: { presetId?: string; imageCount?: number; userRequirement?: string },
  ) =>
    commandBus
      .planTheaterInlineIllustrations<{
        session: TheaterSession;
        illustrations: TheaterInlineIllustration[];
        activeEntries: number;
        triggeredEntries: number;
      }>(sessionId, turnId, opts)
      .then(hydrateSessionEnvelope),
  renderInlineIllustration: (
    sessionId: string,
    turnId: string,
    illustrationId: string,
    opts?: TheaterGenerateCgOptions,
  ) =>
    commandBus
      .renderTheaterInlineIllustration<{
        session: TheaterSession;
        illustration?: TheaterInlineIllustration;
        rendered?: number;
        failed?: number;
      }>(sessionId, turnId, illustrationId, opts)
      .then(hydrateSessionEnvelope),
  deleteInlineIllustration: (sessionId: string, turnId: string, illustrationId: string) =>
    commandBus
      .deleteTheaterInlineIllustration<TheaterSession>(sessionId, turnId, illustrationId)
      .then(hydrateDerivedSessionTurns),
  extractVisualDna: (sessionId: string) =>
    commandBus
      .extractTheaterVisualDna<{
        visualDnaMap: Record<string, string>;
        extractedCount: number;
        model?: string;
        session: TheaterSession;
      }>(sessionId)
      .then(hydrateSessionEnvelope),
  getColabState: () =>
    commandBus.getTheaterColabState<{
      config: ColabComfyConfig;
      status: ColabComfyStatusSnapshot;
    }>(),
  saveColabConfig: (
    config: ColabComfyConfig,
    opts?: { clearHfToken?: boolean },
  ) =>
    commandBus.saveTheaterColabConfig<{
      config: ColabComfyConfig;
      status: ColabComfyStatusSnapshot;
    }>(config as unknown as Record<string, unknown>, opts),
  refreshColabAccounts: () =>
    commandBus.refreshTheaterColabAccounts<{
      accountUsages: ColabAccountUsage[];
      status: ColabComfyStatusSnapshot;
    }>(),
  startColabGrab: () =>
    commandBus.startTheaterColabGrab<{ status: ColabComfyStatusSnapshot }>(),
  cancelColabGrab: () =>
    commandBus.cancelTheaterColabGrab<{ status: ColabComfyStatusSnapshot }>(),
  attachColabSession: (payload: {
    command: string;
    account?: string;
    sessionName: string;
    gpu?: string;
  }) => commandBus.attachTheaterColabSession<{ status: ColabComfyStatusSnapshot }>(payload),
  stopColab: (opts?: { stopRemoteVm?: boolean; command?: string; sessionName?: string }) =>
    commandBus.stopTheaterColab<{ status: ColabComfyStatusSnapshot }>(opts),
  listCardGalleryFiles: (cardId: string) =>
    commandBus.listTheaterCardGalleryFiles<TheaterCardGalleryScan>(cardId),
  setCardGalleryDir: (cardId: string, dirPath: string | null) =>
    commandBus.setTheaterCardGalleryDir<TheaterCardGalleryScan>(cardId, dirPath),
  openCardGalleryDir: (cardId: string) =>
    commandBus.openTheaterCardGalleryDir<{ directory: string }>(cardId),
  downloadCardGalleryImages: (cardId: string, urls: string[]) =>
    commandBus.downloadTheaterCardGalleryImages<TheaterGalleryDownloadReport>(cardId, urls),
};

export async function fileToBase64(file: File): Promise<string> {
  const buffer = await file.arrayBuffer();
  const bytes = new Uint8Array(buffer);
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}
