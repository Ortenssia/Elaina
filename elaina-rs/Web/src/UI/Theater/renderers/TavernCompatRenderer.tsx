import React, { useEffect, useMemo, useRef, useState } from "react";
import type {
  TheaterCharacterCard,
  TheaterInlineIllustration,
  TheaterPreset,
  TheaterRegexScript,
  TheaterSession,
  TheaterTavernHelperScript,
  TheaterWorldbook,
} from "../../../Service/theaterApi";
import type { SandboxSessionHydrationCapability } from "../../../Sandbox/types";
import { matchInlineIllustrationsToParagraphs } from "./TheaterInlineIllustrationCard";
import {
  resolveIllustrationFrameStyle,
  useIllustrationLayoutOverrides,
} from "./illustratedNovelStyle";
import { useTheaterSessionStore } from "../stores/theaterSessionStore";
import {
  TheaterEmptyOpeningGuard,
  TheaterParagraphInlineMedia,
  TheaterStatusDossierFooter,
} from "./theaterTurnBlocks";
import {
  TheaterUniversalStatusBar,
  type TheaterUniversalStatusBarHostProps,
} from "./TheaterUniversalStatusBar";
import {
  stripUnclosedStreamingBlocks,
  unwrapCustomXmlWrapperTags,
} from "./theaterTurnPipeline";
import { resolveMaxLiveSandboxIframes } from "../../../Service/theaterBridgeHost";
import { theaterFoley } from "../theaterFoley";
import {
  TheaterHtmlWidget,
  type TheaterHtmlWidgetSeedContext,
} from "../TheaterHtmlWidget";
import {
  expandLegacyAngleMacros,
  extractTheaterThinkingBlocks,
  stripRawVariableUpdateBlocks,
  type TheaterStatusBlock,
  type TheaterWorldbookGlossTerm,
} from "../theaterRichText";
import {
  resolveEffectiveTavernTypography,
  type TheaterTypographyConfig,
} from "../theaterTypography";
import type {
  CardAccentPalette,
  TheaterStageSurfaceTheme,
} from "../../../Sandbox/themeTokens";
import {
  prepareTavernCompatPageContent,
  splitTavernProseAndHtmlSegments,
  splitTavernProseParagraphs,
  type TavernCompatHtmlWidgetItem,
  type TavernCompatPreparedPage,
} from "./tavernCompatPipeline";
export { splitTavernProseParagraphs };
import {
  buildHostMountSlotWidgetHtml,
  extractStyleSelectorTokens,
  findMatchingInteractiveMountScripts,
} from "./hostMountRouter";
import { isStaticCssOnlyHtmlMarkup } from "./theaterDisplayRegex";
import { TheaterLightShadowWidget } from "./TheaterLightShadowWidget";
import { ReaderWaveformIcon } from "../TheaterReaderBar";
import {
  TheaterInkBleedText,
  TheaterStaticRichText,
} from "./theaterRenderPrimitives";

export interface TavernCompatRendererProps {
  sessionId?: string | null;
  turnId: string;
  rawSource: string;
  streamingPreviewText: string;
  isLiveStreamingTurn: boolean;
  revealNonce: number;
  onBeatRevealDone: (done: boolean) => void;
  onStartEditCurrentPage: () => void;
  mergedDisplayRegexScripts: TheaterRegexScript[];
  activeNodeStatData: Record<string, unknown> | null;
  widgetSeedContext: TheaterHtmlWidgetSeedContext;
  typography: TheaterTypographyConfig;
  activeWorldbookGlossTerms: TheaterWorldbookGlossTerm[];
  frontispieceStatusBlocks: TheaterStatusBlock[];
  totalFrontispieceStatusFields: number;
  showStatusDossierBar: boolean;
  statusExpanded: boolean;
  dossierView: "grimoire" | "card_html";
  wideWidgetModalOpen: boolean;
  stageTheme?: TheaterStageSurfaceTheme;
  cardAccent?: CardAccentPalette | null;
  /** Depth of this floor from the newest turn (`0` = latest turn, `>= 1` = historical turns). */
  floorDepth?: number;
  /** Optional precomputed regex page from parent `useMemo` to avoid running display regexes twice. */
  precomputedPage?: TavernCompatPreparedPage | null;
  /** Optional precomputed 1-to-1 readable paragraphs from `CanonicalTheaterTurn` to avoid re-splitting prose blocks. */
  precomputedReadableParagraphs?: string[];
  dockedStatusIframeActive?: boolean;
  /** Styles dynamically injected by session-level `tavernHelperScripts` (e.g., prose beautifiers). */
  sessionInjectedStyles?: string[];
  /** Runtime hydration capability reported by `TheaterSessionScriptHost` (`Sandbox/host.ts`). */
  sessionHydrationCapability?: SandboxSessionHydrationCapability | null;
  /** Monotonic counter bumped whenever the session fragment hydrator or injected styles update. */
  sessionHydrationRevision?: number;
  /** Enabled session-level `tavernHelperScripts` available for card-agnostic host-mount slot promotion. */
  sessionHelperScripts?: TheaterTavernHelperScript[];
  /** Batched sandbox-side virtual DOM hydrator for unhydrated light-HTML prose/widget fragments. */
  onHydrateLightHtmlFragments?:
    | ((fragments: Record<string, string>, messageId?: number) => Promise<Record<string, string>>)
    | null;
  onToggleStatusExpanded: () => void;
  onChangeDossierView: (view: "grimoire" | "card_html") => void;
  onOpenWideStatusModal: () => void;
  onSwitchToGrimoireMode: () => void;
  onUpdateStatData: (nextStat: Record<string, unknown>, merge: boolean) => void;
  onSetMessage: (messageId: number, message: string, swipeId?: number) => void;
  onCreateMessages: (messages: Array<{ role: "user" | "assistant"; message: string }>) => void;
  onSendText: (text: string) => void;
  onSetInput: (text: string) => void;
  onNotice: (msg: string) => void;
  onSessionUpdated?: (session: TheaterSession) => void;
  onWorldbooksUpdated?: (worldbooks: TheaterWorldbook[]) => void;
  onGlobalVarsUpdated?: (globalVars: Record<string, string>) => void;
  onPresetUpdated?: (preset: TheaterPreset) => void;
  onCardUpdated?: (card: TheaterCharacterCard) => void;
  onGlobalRegexUpdated?: (regexes: TheaterRegexScript[]) => void;
  onTriggerContinue?: () => void;
  activeReaderParagraphIndex?: number | null;
  readerPlaying?: boolean;
  onStartReadFromParagraph?: (paragraphIndex: number) => void;
  inlineIllustrations?: TheaterInlineIllustration[];
  inlineCgBusyId?: string | null;
  onOpenCgOverlay?: (path: string) => void;
  onRenderInlineIllustration?: (illustrationId: string, force?: boolean) => void;
  onDeleteInlineIllustration?: (illustrationId: string) => void;
  /** Shown when CAPUT 1 is a host-DOM script placeholder or short AI prompt-seed opening */
  unsupportedPlaceholderBanner?: {
    kind: "prompt_seed" | "unsupported_placeholder";
    rawSnippet: string;
    hasAlternativeOpenings: boolean;
    onOpenOpeningPicker?: () => void;
    onGeneratePromptSeed?: () => void;
  } | null;
  universalStatusBar?: TheaterUniversalStatusBarHostProps | null;
  showUniversalStatusBar?: boolean;
  universalStatusExplicitOptIn?: boolean;
}

const MAX_HYDRATED_FRAGMENT_CACHE = 96;

const IMG_TAG_RE = /<img\b([^>]*)>/gi;
const IMG_SRC_ATTR_RE =
  /(?:^|\s)src\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/i;
const IMG_DATA_ATTR_RE = /(?:^|\s)data-[a-z][a-z0-9_-]*(?=[\s=/>]|$)/i;
const CUSTOM_DATA_ATTR_RE = /(?:^|\s)(data-[a-z][a-z0-9_-]+)(?=[\s=/>]|$)/gi;
const EMPTY_MOUNT_CONTAINER_RE =
  /<(div|span|section|aside|article|details|p|figure)\b[^>]*(?:\bid\s*=|\bclass\s*=|\bdata-[a-z])[^>]*>\s*<\/\1\s*>/i;
const CUSTOM_ELEMENT_TAG_RE = /<[a-z]+-[a-z0-9-]+\b/i;
const HTML_OPEN_TAG_ATTRS_RE = /<[a-z][a-z0-9-]*\b([^>]*)>/gi;
const TAG_CLASS_ATTR_RE = /(?:^|\s)class\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/i;
const TAG_ID_ATTR_RE = /(?:^|\s)id\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/i;
const HOST_MOUNT_SCRIPT_ID_ATTR_RE = /data-elaina-host-mount-slot="1"\s+data-script-id="([^"]+)"/g;

function fastFragmentHash(raw: string): string {
  let h1 = 2166136261;
  let h2 = 33554467;
  for (let i = 0; i < raw.length; i++) {
    const c = raw.charCodeAt(i);
    h1 ^= c;
    h1 = Math.imul(h1, 16777619);
    h2 ^= c ^ (i & 0xff);
    h2 = Math.imul(h2, 16777619);
  }
  return `${raw.length}_${(h1 >>> 0).toString(36)}_${(h2 >>> 0).toString(36)}`;
}

/**
 * Signal-driven static fragment hydration eligibility (zero per-card whitelists).
 * Short-circuits immediately to `false` when `!hydrationActive` so cards without DOM
 * observing / render-listening / style-injecting session scripts incur zero overhead.
 */
function needsSandboxFragmentHydration(
  html: string,
  hydrationActive: boolean,
  styleTokenSet: ReadonlySet<string>,
): boolean {
  if (!hydrationActive || !html || !html.includes("<")) return false;

  // 1. Unhydrated <img> (missing/empty/`#` src OR any data-* attr on <img>)
  IMG_TAG_RE.lastIndex = 0;
  let imgMatch: RegExpExecArray | null;
  while ((imgMatch = IMG_TAG_RE.exec(html)) !== null) {
    const attrs = imgMatch[1] ?? "";
    const srcMatch = IMG_SRC_ATTR_RE.exec(attrs);
    const srcVal = (srcMatch?.[1] ?? srcMatch?.[2] ?? srcMatch?.[3] ?? "").trim();
    if (!srcVal || srcVal === "#" || IMG_DATA_ATTR_RE.test(attrs)) {
      return true;
    }
  }

  // 3. Empty mount container (<(div|span|section|aside|article|details|p|figure)...></\1>)
  if (EMPTY_MOUNT_CONTAINER_RE.test(html)) return true;

  // 4. Custom element tag (<[a-z]+-[a-z0-9-]+\b)
  if (CUSTOM_ELEMENT_TAG_RE.test(html)) return true;

  // 2 & 5. Custom data-* attributes (excluding data-elaina-*/data-testid) and class/id
  // tokens intersecting styleTokenSet extracted from sessionInjectedStyles.
  const markupOnly =
    html.includes("<style") || html.includes("<STYLE")
      ? html.replace(/<style\b[^>]*>[\s\S]*?<\/style\s*>/gi, "")
      : html;
  HTML_OPEN_TAG_ATTRS_RE.lastIndex = 0;
  let tagMatch: RegExpExecArray | null;
  while ((tagMatch = HTML_OPEN_TAG_ATTRS_RE.exec(markupOnly)) !== null) {
    const attrs = tagMatch[1] ?? "";
    if (!attrs) continue;
    if (attrs.includes("data-") || attrs.includes("DATA-")) {
      CUSTOM_DATA_ATTR_RE.lastIndex = 0;
      let dm: RegExpExecArray | null;
      while ((dm = CUSTOM_DATA_ATTR_RE.exec(attrs)) !== null) {
        const attrName = (dm[1] ?? "").toLowerCase();
        if (attrName && !attrName.startsWith("data-elaina-") && attrName !== "data-testid") {
          return true;
        }
      }
    }
    if (styleTokenSet.size > 0) {
      const idMatch = TAG_ID_ATTR_RE.exec(attrs);
      const idVal = (idMatch?.[1] ?? idMatch?.[2] ?? idMatch?.[3] ?? "").trim();
      if (idVal && styleTokenSet.has(`#${idVal}`)) {
        return true;
      }
      const classMatch = TAG_CLASS_ATTR_RE.exec(attrs);
      const classVal = (classMatch?.[1] ?? classMatch?.[2] ?? classMatch?.[3] ?? "").trim();
      if (classVal) {
        for (const cls of classVal.split(/\s+/)) {
          if (cls && styleTokenSet.has(`.${cls}`)) {
            return true;
          }
        }
      }
    }
  }

  return false;
}

/**
 * SillyTavern compatibility page renderer:
 * - Streaming budget: zero `markdownOnly` display regex runs or sandbox iframe renders
 *   while tokens are streaming; renders a lightweight prose preview until `GENERATION_ENDED`.
 * - Finalized render: skips heuristic `extractTheaterStatusBlocks` disassembly and runs
 *   the faithful `markdownOnly` display pipeline + sandboxed widget frames.
 * - Enforces bounded concurrent live iframes (suppresses duplicate footer status iframes
 *   when the wide status modal is open) and exposes a 1-click fallback to Grimoire mode.
 */
export const TavernCompatRenderer: React.FC<TavernCompatRendererProps> = ({
  sessionId,
  turnId,
  rawSource,
  streamingPreviewText,
  isLiveStreamingTurn,
  revealNonce,
  onBeatRevealDone,
  onStartEditCurrentPage: _onStartEditCurrentPage,
  mergedDisplayRegexScripts,
  activeNodeStatData,
  widgetSeedContext,
  typography,
  activeWorldbookGlossTerms,
  frontispieceStatusBlocks,
  totalFrontispieceStatusFields,
  showStatusDossierBar,
  statusExpanded,
  dossierView,
  wideWidgetModalOpen,
  stageTheme = "parchment",
  cardAccent = null,
  floorDepth = 0,
  precomputedPage = null,
  precomputedReadableParagraphs,
  dockedStatusIframeActive = false,
  sessionInjectedStyles,
  sessionHydrationCapability = null,
  sessionHydrationRevision = 0,
  sessionHelperScripts,
  onHydrateLightHtmlFragments = null,
  onToggleStatusExpanded,
  onChangeDossierView,
  onOpenWideStatusModal,
  onSwitchToGrimoireMode,
  onUpdateStatData,
  onSetMessage,
  onCreateMessages,
  onSendText,
  onSetInput,
  onNotice,
  onSessionUpdated,
  onWorldbooksUpdated,
  onGlobalVarsUpdated,
  onPresetUpdated,
  onCardUpdated,
  onGlobalRegexUpdated,
  onTriggerContinue,
  activeReaderParagraphIndex = null,
  readerPlaying = false,
  onStartReadFromParagraph,
  inlineIllustrations,
  inlineCgBusyId = null,
  onOpenCgOverlay,
  onRenderInlineIllustration,
  onDeleteInlineIllustration,
  unsupportedPlaceholderBanner,
  universalStatusBar = null,
  showUniversalStatusBar = false,
  universalStatusExplicitOptIn,
}) => {
  const [activeJsWidgetIds, setActiveJsWidgetIds] = useState<string[]>([]);
  const [reloadCounts, setReloadCounts] = useState<Record<string, number>>({});
  const [expandedInlineWidget, setExpandedInlineWidget] = useState<TavernCompatHtmlWidgetItem | null>(null);
  const [activeStatusWidgetIdx, setActiveStatusWidgetIdx] = useState<number>(0);
  const [statusWidgetPrioritized, setStatusWidgetPrioritized] = useState<boolean>(false);
  const [widgetDiagCounts, setWidgetDiagCounts] = useState<Record<string, number>>({});
  const [statusContentInsetRight, setStatusContentInsetRight] = useState<number>(0);
  const [inlineContentInsetRight, setInlineContentInsetRight] = useState<Record<string, number>>(
    {},
  );
  const hydratedFragmentsCacheRef = useRef<Map<string, string>>(new Map());
  const hydrationUnchangedRetriesRef = useRef<Set<string>>(new Set());
  const [hydratedRenderTick, setHydratedRenderTick] = useState<number>(0);
  const activeCard = useTheaterSessionStore((s) => s.activeCard);
  const layoutOverrides = useIllustrationLayoutOverrides();
  const figureIndexById = useMemo(() => {
    const map = new Map<string, number>();
    (inlineIllustrations ?? []).forEach((ill, idx) => {
      map.set(ill.id, idx);
    });
    return map;
  }, [inlineIllustrations]);

  useEffect(() => {
    setActiveJsWidgetIds([]);
    setExpandedInlineWidget(null);
    setActiveStatusWidgetIdx(0);
    setStatusWidgetPrioritized(false);
    setWidgetDiagCounts({});
    setStatusContentInsetRight(0);
    setInlineContentInsetRight({});
  }, [turnId]);

  useEffect(() => {
    setStatusContentInsetRight(0);
  }, [activeStatusWidgetIdx]);

  useEffect(() => {
    hydratedFragmentsCacheRef.current.clear();
    hydrationUnchangedRetriesRef.current.clear();
    setHydratedRenderTick((v) => v + 1);
  }, [sessionId]);

  useEffect(() => {
    if (!expandedInlineWidget) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        setExpandedInlineWidget(null);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [expandedInlineWidget]);

  const streamingCleanPreview = useMemo(() => {
    if (!isLiveStreamingTurn) return "";
    const split = extractTheaterThinkingBlocks(streamingPreviewText);
    return expandLegacyAngleMacros(
      unwrapCustomXmlWrapperTags(
        stripUnclosedStreamingBlocks(
          stripRawVariableUpdateBlocks(split.prose)
            .replace(/<!--[\s\S]*?-->/g, "")
            .replace(
              /<(option_list|options_list|choice_list|action_list|action_options|options|choices|sparks|suggestions|ta_choices|tw_choices|status_bar|status_panel)\b[^>]*>[\s\S]*?(?:<\/\1\s*>|$)/gi,
              "",
            ),
        ),
        { unwrapStatusWrappers: true, unwrapUnderscoreTags: true },
      ),
      widgetSeedContext.personaName,
      widgetSeedContext.charData?.name,
    )
      .replace(/\r\n?/g, "\n")
      .replace(/^(?:[ \t]*\n)+/, "")
      .replace(/\n{3,}/g, "\n\n");
  }, [
    isLiveStreamingTurn,
    streamingPreviewText,
    widgetSeedContext.personaName,
    widgetSeedContext.charData?.name,
  ]);

  const prepared = useMemo(() => {
    if (isLiveStreamingTurn) return null;
    if (precomputedPage) return precomputedPage;
    return prepareTavernCompatPageContent({
      rawSource,
      scripts: mergedDisplayRegexScripts,
      statData: activeNodeStatData,
      charName: widgetSeedContext.charData?.name,
      userName: widgetSeedContext.personaName,
      floorDepth,
    });
  }, [
    isLiveStreamingTurn,
    precomputedPage,
    rawSource,
    mergedDisplayRegexScripts,
    activeNodeStatData,
    widgetSeedContext.charData?.name,
    widgetSeedContext.personaName,
    floorDepth,
  ]);

  const isModernSurface = stageTheme !== "parchment";
  const isDarkStage =
    stageTheme === "nocturne" ||
    (stageTheme === "adaptive" && Boolean(cardAccent?.isDarkCard));

  const effectiveTavernTypography = useMemo<TheaterTypographyConfig>(
    () =>
      resolveEffectiveTavernTypography({
        typography,
        stageTheme,
        cardAccent,
      }),
    [typography, stageTheme, cardAccent],
  );

  const effectiveSharedStyles = useMemo<string[]>(() => {
    const base = prepared?.sharedStyles ?? [];
    const injected = sessionInjectedStyles ?? [];
    if (base.length === 0 && injected.length === 0) return [];
    const out: string[] = [];
    const seen = new Set<string>();
    for (const css of base) {
      const trimmed = typeof css === "string" ? css.trim() : "";
      if (!trimmed || seen.has(trimmed)) continue;
      seen.add(trimmed);
      out.push(css);
    }
    for (const css of injected) {
      const trimmed = typeof css === "string" ? css.trim() : "";
      if (!trimmed || seen.has(trimmed)) continue;
      seen.add(trimmed);
      out.push(css);
    }
    return out;
  }, [prepared?.sharedStyles, sessionInjectedStyles]);

  const styleTokenSet = useMemo<Set<string>>(
    () => extractStyleSelectorTokens(sessionInjectedStyles ?? []),
    [sessionInjectedStyles, sessionHydrationRevision],
  );

  const hydrationActive = Boolean(
    onHydrateLightHtmlFragments &&
      (Boolean(sessionHydrationCapability?.hasDomObserver) ||
        Boolean(sessionHydrationCapability?.hasRenderListener) ||
        (sessionInjectedStyles?.length ?? 0) > 0),
  );

  const {
    effectiveStatusWidgets,
    dedicatedStatusScriptIds,
  } = useMemo(() => {
    const rawStatusWidgets = prepared?.statusWidgets ?? [];
    const mountedIds = new Set<string>();

    // Collect script IDs already mounted via dedicated `host_status_*` widgets or pre-promoted slots.
    for (const sw of rawStatusWidgets) {
      if (sw.id.startsWith("host_status_")) {
        mountedIds.add(sw.id.slice("host_status_".length));
      }
      if (sw.html.includes('data-elaina-host-mount-slot="1"')) {
        HOST_MOUNT_SCRIPT_ID_ATTR_RE.lastIndex = 0;
        let m: RegExpExecArray | null;
        while ((m = HOST_MOUNT_SCRIPT_ID_ATTR_RE.exec(sw.html)) !== null) {
          if (m[1]) mountedIds.add(m[1]);
        }
      }
    }

    if (
      rawStatusWidgets.length === 0 ||
      !sessionHelperScripts ||
      sessionHelperScripts.length === 0
    ) {
      return {
        effectiveStatusWidgets: rawStatusWidgets,
        dedicatedStatusScriptIds: mountedIds,
      };
    }

    const promoted = rawStatusWidgets.map((sw) => {
      if (!(sw.isStaticCssOnlyHtml || isStaticCssOnlyHtmlMarkup(sw.html))) {
        return sw;
      }
      const matched = findMatchingInteractiveMountScripts(
        sw.html,
        sessionHelperScripts,
      ).filter((sc) => !mountedIds.has(sc.id));
      if (matched.length === 0) return sw;
      for (const sc of matched) mountedIds.add(sc.id);
      return {
        ...sw,
        html: buildHostMountSlotWidgetHtml(sw.html, matched, {
          messageId: widgetSeedContext.currentMessageId,
          title: sw.name,
        }),
        isStaticLightHtml: false,
        isStaticCssOnlyHtml: false,
      };
    });

    return {
      effectiveStatusWidgets: promoted,
      dedicatedStatusScriptIds: mountedIds,
    };
  }, [prepared?.statusWidgets, sessionHelperScripts, widgetSeedContext.currentMessageId]);

  const { parsedPreparedBlocks, effectiveInlineWidgets } = useMemo(() => {
    if (!prepared?.blocks) {
      return {
        parsedPreparedBlocks: [] as Array<
          | { kind: "widget"; widget: TavernCompatHtmlWidgetItem }
          | {
              kind: "prose";
              grouped: Array<
                | { kind: "prose_group"; paragraphs: string[] }
                | { kind: "html"; text: string; compactHtml: string; isBlockHtml: boolean }
                | { kind: "promoted_widget"; widget: TavernCompatHtmlWidgetItem }
              >;
            }
        >,
        effectiveInlineWidgets: [] as TavernCompatHtmlWidgetItem[],
      };
    }

    // Guard against double-mounting any script already owned by a dedicated status bar or host opening.
    const excludedInlineScriptIds = new Set<string>(dedicatedStatusScriptIds);
    for (const w of prepared.inlineWidgets) {
      if (w.id.startsWith("host_opening_")) {
        excludedInlineScriptIds.add(w.id.slice("host_opening_".length));
      }
      if (w.html.includes('data-elaina-host-mount-slot="1"')) {
        HOST_MOUNT_SCRIPT_ID_ATTR_RE.lastIndex = 0;
        let m: RegExpExecArray | null;
        while ((m = HOST_MOUNT_SCRIPT_ID_ATTR_RE.exec(w.html)) !== null) {
          if (m[1]) excludedInlineScriptIds.add(m[1]);
        }
      }
    }

    const inlineCandidateScripts = (sessionHelperScripts ?? []).filter(
      (sc) => sc.enabled && !excludedInlineScriptIds.has(sc.id),
    );
    const isOpeningFloor = widgetSeedContext.currentMessageId === 0;

    const tryPromoteInlineSlot = (
      slotId: string,
      slotName: string,
      slotHtml: string,
    ): TavernCompatHtmlWidgetItem | null => {
      if (inlineCandidateScripts.length === 0) return null;
      const matched = findMatchingInteractiveMountScripts(slotHtml, inlineCandidateScripts);
      if (matched.length === 0) return null;
      const resolvedTitle = slotName || matched[0]?.name || "卡内交互组件";
      return {
        id: slotId,
        name: resolvedTitle,
        html: buildHostMountSlotWidgetHtml(slotHtml, matched, {
          messageId: widgetSeedContext.currentMessageId,
          title: resolvedTitle,
          isOpening: isOpeningFloor,
        }),
        isStatusWidget: false,
        isStaticLightHtml: false,
        isStaticCssOnlyHtml: false,
      };
    };

    const collectedInlineWidgets: TavernCompatHtmlWidgetItem[] = [];
    const blocks = prepared.blocks.map((block, bIdx) => {
      if (block.kind !== "prose") {
        let widget = block.widget;
        if (widget.isStaticLightHtml || isStaticCssOnlyHtmlMarkup(widget.html)) {
          const promoted = tryPromoteInlineSlot(widget.id, widget.name, widget.html);
          if (promoted) {
            widget = promoted;
          }
        }
        collectedInlineWidgets.push(widget);
        return { kind: "widget" as const, widget };
      }
      const segments = splitTavernProseAndHtmlSegments(block.text);
      const grouped: Array<
        | { kind: "prose_group"; paragraphs: string[] }
        | { kind: "html"; text: string; compactHtml: string; isBlockHtml: boolean }
        | { kind: "promoted_widget"; widget: TavernCompatHtmlWidgetItem }
      > = [];
      let htmlSegIdx = 0;
      for (const seg of segments) {
        if (seg.kind === "prose") {
          const last = grouped[grouped.length - 1];
          if (last && last.kind === "prose_group") {
            last.paragraphs.push(seg.text);
          } else {
            grouped.push({ kind: "prose_group", paragraphs: [seg.text] });
          }
        } else {
          const isBlockHtml = Boolean(seg.isBlockHtml);
          const compactHtml = isBlockHtml
            ? seg.text
            : seg.text
                .replace(/\r\n?/g, "\n")
                .replace(/\n(?:[ \t]*\n){2,}/g, "\n\n");
          const promoted = tryPromoteInlineSlot(
            `host_mount_slot_${bIdx}_${htmlSegIdx}_${fastFragmentHash(compactHtml)}`,
            "",
            compactHtml,
          );
          htmlSegIdx += 1;
          if (promoted) {
            collectedInlineWidgets.push(promoted);
            grouped.push({ kind: "promoted_widget", widget: promoted });
          } else {
            grouped.push({
              kind: "html",
              text: seg.text,
              compactHtml,
              isBlockHtml,
            });
          }
        }
      }
      return { kind: "prose" as const, grouped };
    });

    return {
      parsedPreparedBlocks: blocks,
      effectiveInlineWidgets: collectedInlineWidgets,
    };
  }, [
    prepared?.blocks,
    prepared?.inlineWidgets,
    sessionHelperScripts,
    dedicatedStatusScriptIds,
    widgetSeedContext.currentMessageId,
  ]);

  const eligibleHydrationFragments = useMemo<Record<string, string>>(() => {
    if (isLiveStreamingTurn || !prepared || !hydrationActive) return {};
    const out: Record<string, string> = {};
    const collect = (rawHtml: string) => {
      if (!needsSandboxFragmentHydration(rawHtml, hydrationActive, styleTokenSet)) return;
      const hash = fastFragmentHash(rawHtml);
      if (!(hash in out)) {
        out[hash] = rawHtml;
      }
    };
    for (const item of parsedPreparedBlocks) {
      if (item.kind === "widget") {
        if (item.widget.isStaticLightHtml) {
          collect(item.widget.html);
        }
      } else {
        for (const group of item.grouped) {
          if (group.kind === "html") {
            collect(group.compactHtml);
          }
        }
      }
    }
    for (const sw of effectiveStatusWidgets) {
      if (sw.isStaticCssOnlyHtml || isStaticCssOnlyHtmlMarkup(sw.html)) {
        collect(sw.html);
      }
    }
    return out;
  }, [
    isLiveStreamingTurn,
    prepared,
    hydrationActive,
    styleTokenSet,
    parsedPreparedBlocks,
    effectiveStatusWidgets,
  ]);

  const hydrationSessionKey = sessionId ?? "none";

  const hydrationFloorScope = useMemo(() => {
    let statHash = "0";
    if (activeNodeStatData) {
      try {
        const serialized = JSON.stringify(activeNodeStatData);
        statHash = serialized ? fastFragmentHash(serialized) : "0";
      } catch {
        statHash = "err";
      }
    }
    return `${turnId}:${widgetSeedContext.currentMessageId ?? "none"}:${statHash}`;
  }, [turnId, widgetSeedContext.currentMessageId, activeNodeStatData]);

  useEffect(() => {
    if (!onHydrateLightHtmlFragments || isLiveStreamingTurn) return;
    const entries = Object.entries(eligibleHydrationFragments);
    if (entries.length === 0) return;

    const cache = hydratedFragmentsCacheRef.current;
    const uncached: Record<string, string> = {};
    let uncachedCount = 0;
    for (const [fragHash, rawHtml] of entries) {
      const cacheKey = `${hydrationSessionKey}:${hydrationFloorScope}:${sessionHydrationRevision}:${fragHash}`;
      if (!cache.has(cacheKey)) {
        uncached[fragHash] = rawHtml;
        uncachedCount += 1;
      }
    }
    if (uncachedCount === 0) return;

    let cancelled = false;
    let retryTimer: number | null = null;
    const runBatch = (batch: Record<string, string>, isRetry: boolean) => {
      void onHydrateLightHtmlFragments(batch, widgetSeedContext.currentMessageId)
        .then((hydratedMap) => {
          if (cancelled) return;
          let anyChanged = false;
          const retryBatch: Record<string, string> = {};
          let retryCount = 0;
          for (const [fragHash, origHtml] of Object.entries(batch)) {
            const nextHtml =
              hydratedMap && typeof hydratedMap[fragHash] === "string"
                ? hydratedMap[fragHash]
                : origHtml;
            const cacheKey = `${hydrationSessionKey}:${hydrationFloorScope}:${sessionHydrationRevision}:${fragHash}`;
            if (nextHtml === origHtml && !isRetry && !hydrationUnchangedRetriesRef.current.has(cacheKey)) {
              // Avoid permanently poisoning the cache if the session script host was still booting
              // or hit its RPC timeout on the first pass; retry once after a short settle delay.
              hydrationUnchangedRetriesRef.current.add(cacheKey);
              retryBatch[fragHash] = origHtml;
              retryCount += 1;
              continue;
            }
            if (cache.has(cacheKey)) {
              cache.delete(cacheKey);
            } else if (cache.size >= MAX_HYDRATED_FRAGMENT_CACHE) {
              const oldestKey = cache.keys().next().value;
              if (oldestKey !== undefined) cache.delete(oldestKey);
            }
            cache.set(cacheKey, nextHtml);
            if (nextHtml !== origHtml) {
              anyChanged = true;
            }
          }
          if (anyChanged) {
            setHydratedRenderTick((v) => v + 1);
          }
          if (retryCount > 0 && !cancelled) {
            retryTimer = window.setTimeout(() => {
              retryTimer = null;
              if (!cancelled) runBatch(retryBatch, true);
            }, 700);
          }
        })
        .catch(() => {
          // Non-fatal: keep original static light HTML rendered via Shadow DOM.
        });
    };

    runBatch(uncached, false);

    return () => {
      cancelled = true;
      if (retryTimer !== null) window.clearTimeout(retryTimer);
    };
  }, [
    onHydrateLightHtmlFragments,
    isLiveStreamingTurn,
    eligibleHydrationFragments,
    hydrationSessionKey,
    hydrationFloorScope,
    sessionHydrationRevision,
    widgetSeedContext.currentMessageId,
  ]);

  const resolveHydratedLightHtml = (rawHtml: string): string => {
    void hydratedRenderTick;
    if (!needsSandboxFragmentHydration(rawHtml, hydrationActive, styleTokenSet)) return rawHtml;
    const fragHash = fastFragmentHash(rawHtml);
    const cacheKey = `${hydrationSessionKey}:${hydrationFloorScope}:${sessionHydrationRevision}:${fragHash}`;
    return hydratedFragmentsCacheRef.current.get(cacheKey) ?? rawHtml;
  };

  // Must run unconditionally above the streaming early return to satisfy React's Rules of Hooks.
  const inlineIllustrationMatch = useMemo(() => {
    if (!inlineIllustrations || inlineIllustrations.length === 0) {
      return {
        byParagraph: new Map<number, TheaterInlineIllustration[]>(),
        unmatched: [] as TheaterInlineIllustration[],
      };
    }
    if (precomputedReadableParagraphs) {
      return matchInlineIllustrationsToParagraphs(
        precomputedReadableParagraphs,
        inlineIllustrations,
      );
    }
    if (!prepared?.blocks) {
      return {
        byParagraph: new Map<number, TheaterInlineIllustration[]>(),
        unmatched: [] as TheaterInlineIllustration[],
      };
    }
    const allParas: string[] = [];
    for (const block of prepared.blocks) {
      if (block.kind !== "prose") continue;
      for (const seg of splitTavernProseAndHtmlSegments(block.text)) {
        if (seg.kind === "prose") allParas.push(seg.text);
      }
    }
    return matchInlineIllustrationsToParagraphs(allParas, inlineIllustrations);
  }, [precomputedReadableParagraphs, prepared?.blocks, inlineIllustrations]);

  // Streaming path: lightweight throttled prose preview, zero iframe mounts / zero regex passes.
  if (isLiveStreamingTurn || !prepared) {
    const streamParagraphs = streamingCleanPreview
      ? splitTavernProseParagraphs(streamingCleanPreview)
      : [];
    return (
      <div className="tavern-prose-column space-y-2">
        <div
          className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 font-sans text-[10.5px] ${
            isModernSurface
              ? isDarkStage
                ? "border-[var(--card-border,rgba(148,163,184,0.24))] bg-[var(--card-tint,rgba(255,255,255,0.05))] text-[#D1D5DB]"
                : "border-[var(--card-border,rgba(148,163,184,0.28))] bg-[var(--card-tint,rgba(107,114,128,0.05))] text-[#374151]"
              : "border-[#C5A265]/45 bg-[#F7EFE0]/90 text-[#5C4426]"
          }`}
        >
          <span
            className="h-1.5 w-1.5 rounded-full animate-pulse"
            style={{ backgroundColor: isModernSurface ? "var(--card-accent, #6B7280)" : "#B08A4E" }}
          />
          <span>酒馆原版流式预览 · 生成完毕后自动挂载卡内界面</span>
        </div>
        {streamParagraphs.length > 0 ? (
          <div className="tavern-prose-flow">
            {streamParagraphs.map((para, pIdx) => {
              const isLastPara = pIdx === streamParagraphs.length - 1;
              return (
                <p
                  key={`tavern-stream-p-${turnId}-${pIdx}`}
                  className={`theater-manuscript-para whitespace-pre-wrap ${
                    isLastPara ? "newly-arrived" : ""
                  } ${isModernSurface ? "tavern-modern-prose" : "text-[#2A1F19]"}`}
                >
                  {isLastPara ? (
                    <TheaterInkBleedText
                      text={para}
                      beatKey={`${turnId}:tavern-stream:${pIdx}`}
                      isStreaming={true}
                      revealNonce={revealNonce}
                      onDoneChange={onBeatRevealDone}
                      typography={effectiveTavernTypography}
                      worldbookTerms={activeWorldbookGlossTerms}
                      calmGlossMode={true}
                      isDarkSurface={isDarkStage}
                    />
                  ) : (
                    <TheaterStaticRichText
                      text={para}
                      typography={effectiveTavernTypography}
                      worldbookTerms={activeWorldbookGlossTerms}
                      calmGlossMode={true}
                      isDarkSurface={isDarkStage}
                    />
                  )}
                </p>
              );
            })}
          </div>
        ) : null}
      </div>
    );
  }

  const inlineWidgets: TavernCompatHtmlWidgetItem[] = effectiveInlineWidgets;
  const statusWidgets: TavernCompatHtmlWidgetItem[] = effectiveStatusWidgets;
  const maxLiveIframes = resolveMaxLiveSandboxIframes();
  const hasFooterContent =
    showStatusDossierBar &&
    (frontispieceStatusBlocks.length > 0 || statusWidgets.length > 0);

  // Separate static zero-iframe Shadow DOM light-frontend blocks from interactive JS sandbox widgets.
  const interactiveInlineWidgets = inlineWidgets.filter((w) => !w.isStaticLightHtml);
  const inlineModalActive = Boolean(expandedInlineWidget && !expandedInlineWidget.isStaticLightHtml);
  const anyModalIframeOpen = wideWidgetModalOpen || inlineModalActive;
  const reservedExternalIframes =
    (anyModalIframeOpen ? 1 : 0) + (dockedStatusIframeActive && !anyModalIframeOpen ? 1 : 0);
  const clampedStatusIdx =
    statusWidgets.length > 0 ? Math.min(activeStatusWidgetIdx, statusWidgets.length - 1) : 0;
  const activeStatusWidget = statusWidgets[clampedStatusIdx] ?? null;
  const activeStatusWidgetCanShadowFallback = Boolean(
    activeStatusWidget &&
      (activeStatusWidget.isStaticCssOnlyHtml ||
        isStaticCssOnlyHtmlMarkup(activeStatusWidget.html)),
  );
  const showFramelessStatusSection =
    showStatusDossierBar &&
    statusWidgets.length > 0 &&
    dossierView !== "grimoire" &&
    !dockedStatusIframeActive;
  const reserveSlotForStatusWidget =
    statusWidgetPrioritized &&
    showFramelessStatusSection &&
    !anyModalIframeOpen &&
    !activeStatusWidgetCanShadowFallback &&
    maxLiveIframes - reservedExternalIframes >= 1;
  // Enforce platform-configurable concurrent iframe budget:
  // - Static HTML+CSS light-frontend widgets render via Shadow DOM and consume 0 iframe slots.
  // - Interactive JS widgets beyond the concurrent budget render an explicit 1-click mount card
  //   instead of being silently dropped.
  const visibleInlineBudget = Math.max(
    0,
    maxLiveIframes - reservedExternalIframes - (reserveSlotForStatusWidget ? 1 : 0),
  );

  const mountedJsWidgetIdSet = new Set<string>();
  const prioritizedIds = [
    ...activeJsWidgetIds.filter((id) => interactiveInlineWidgets.some((w) => w.id === id)),
    ...interactiveInlineWidgets.map((w) => w.id),
  ];
  for (const id of prioritizedIds) {
    if (mountedJsWidgetIdSet.size >= visibleInlineBudget) break;
    mountedJsWidgetIdSet.add(id);
  }

  const remainingIframeSlots = Math.max(
    0,
    maxLiveIframes - mountedJsWidgetIdSet.size - reservedExternalIframes,
  );
  const activeStatusHasDiagWarning = activeStatusWidget
    ? (widgetDiagCounts[activeStatusWidget.id] ?? 0) > 0
    : false;

  const handleActivateJsWidget = (widgetId: string) => {
    theaterFoley.playClick("soft");
    setStatusWidgetPrioritized(false);
    setActiveJsWidgetIds((prev) => [widgetId, ...prev.filter((id) => id !== widgetId)]);
  };

  const handleReloadWidget = (widgetId: string) => {
    theaterFoley.playClick("soft");
    setReloadCounts((prev) => ({ ...prev, [widgetId]: (prev[widgetId] ?? 0) + 1 }));
  };

  let interactiveMountOrder = 0;
  let renderedProseParaCounter = 0;

  const renderInlineWidget = (w: TavernCompatHtmlWidgetItem) => {
    const isStatic = Boolean(w.isStaticLightHtml);
    const isMountedJs = !isStatic && mountedJsWidgetIdSet.has(w.id);
    const shouldLazyMount = isMountedJs && interactiveMountOrder > 0;
    if (isMountedJs) interactiveMountOrder += 1;
    const hasDiagWarning = (widgetDiagCounts[w.id] ?? 0) > 0;
    const inlineInsetRight = inlineContentInsetRight[w.id] ?? 0;

    return (
      <div
        key={`tavern-inline-${w.id}-${turnId}`}
        onClick={(e) => e.stopPropagation()}
        className="group/widget relative pt-6 mb-2 w-full font-sans tracking-normal"
      >
        {/* Zero-flow-height hover/focus micro-bar anchored cleanly above the widget's top-right edge
            (recovers ~34px vertical space while never overlapping card top-right controls; remains
            visible on touch/narrow viewports or when diagnostics report severe blocking errors). */}
        <div className="pointer-events-none relative z-10 h-0 w-full overflow-visible">
          <div
            data-testid="widget-external-bar"
            style={inlineInsetRight > 0 ? { right: `${inlineInsetRight}px` } : undefined}
            className={`pointer-events-auto absolute right-0 bottom-0 inline-flex items-center gap-1 rounded-full border px-1.5 py-[1px] text-[10px] leading-[1.35] shadow-sm transition-opacity duration-150 ${
              hasDiagWarning
                ? "opacity-95"
                : "opacity-0 max-sm:opacity-80 [@media(hover:none)]:opacity-80 group-hover/widget:opacity-100 focus-within:opacity-100"
            } ${
              isModernSurface
                ? isDarkStage
                  ? "border-[var(--card-border,rgba(148,163,184,0.22))] bg-[#1B1D22]/92 text-[#D1D5DB]"
                  : "border-[var(--card-border,rgba(148,163,184,0.28))] bg-white/95 text-[#4B5563]"
                : "border-[#C5A265]/40 bg-[#FAF5EA]/92 text-[#5C4426]"
            }`}
          >
            <span className="max-w-[140px] truncate px-1 opacity-80">{w.name}</span>
            {isMountedJs && (
              <button
                type="button"
                onClick={() => handleReloadWidget(w.id)}
                className={`rounded-full px-1.5 py-0.5 cursor-pointer ${
                  isDarkStage
                    ? "hover:bg-white/10"
                    : isModernSurface
                      ? "hover:bg-black/5"
                      : "hover:bg-[#EFE2C6]"
                }`}
                title="重新挂载此组件"
                aria-label="重新挂载此组件"
              >
                ↻
              </button>
            )}
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("brass");
                setExpandedInlineWidget(w);
              }}
              className={`rounded-full px-1.5 py-0.5 font-medium cursor-pointer ${
                isModernSurface
                  ? "text-[var(--card-accent-ink,#374151)] hover:bg-black/5"
                  : isDarkStage
                    ? "text-[#C9B3E6] hover:bg-white/10"
                    : "text-[#38487E] hover:bg-[#ECE8F4]"
              }`}
              title="在宽幅视窗中展开查看"
              aria-label="在宽幅视窗中展开查看"
            >
              ⤢
            </button>
          </div>
        </div>

        {isStatic ? (
          <TheaterLightShadowWidget
            html={resolveHydratedLightHtml(w.html)}
            title={w.name}
            stageTheme={stageTheme}
            cardAccent={cardAccent}
            sharedStyles={effectiveSharedStyles}
            onSetInput={onSetInput}
          />
        ) : isMountedJs ? (
          <TheaterHtmlWidget
            sessionId={sessionId}
            widget={w}
            seed={widgetSeedContext}
            sharedStyles={prepared.sharedStyles}
            minHeight={96}
            maxHeight={16000}
            reloadVersion={reloadCounts[w.id] ?? 0}
            lazyMount={shouldLazyMount}
            onContentBoundsChange={({ contentInsetRight }) => {
              const safeInset =
                Number.isFinite(contentInsetRight) && contentInsetRight > 0
                  ? Math.round(contentInsetRight)
                  : 0;
              setInlineContentInsetRight((prev) =>
                (prev[w.id] ?? 0) === safeInset ? prev : { ...prev, [w.id]: safeInset },
              );
            }}
            onDiagnosticsChange={(diag) => {
              const count =
                diag.scriptErrors.length + (diag.tauriLeakDetected ? 1 : 0);
              setWidgetDiagCounts((prev) =>
                (prev[w.id] ?? 0) === count ? prev : { ...prev, [w.id]: count },
              );
            }}
            onUpdateStatData={onUpdateStatData}
            onSetMessage={onSetMessage}
            onCreateMessages={onCreateMessages}
            onSendText={onSendText}
            onSetInput={onSetInput}
            onNotice={onNotice}
            onFallbackToGrimoire={onSwitchToGrimoireMode}
            onRequestReload={() => handleReloadWidget(w.id)}
            onRequestExpand={() => {
              theaterFoley.playClick("brass");
              setExpandedInlineWidget(w);
            }}
            onSessionUpdated={onSessionUpdated}
            onWorldbooksUpdated={onWorldbooksUpdated}
            onGlobalVarsUpdated={onGlobalVarsUpdated}
            onPresetUpdated={onPresetUpdated}
            onCardUpdated={onCardUpdated}
            onGlobalRegexUpdated={onGlobalRegexUpdated}
            onTriggerContinue={onTriggerContinue}
          />
        ) : (
          <div
            className={`flex items-center justify-between gap-2 rounded-lg border border-dashed px-3 py-2 text-[11.5px] ${
              isModernSurface
                ? isDarkStage
                  ? "border-[var(--card-border,rgba(148,163,184,0.28))] bg-[#1F2229]/85 text-[#D1D5DB]"
                  : "border-[var(--card-border,rgba(148,163,184,0.34))] bg-[var(--card-tint,rgba(107,114,128,0.05))] text-[#4B5563]"
                : "border-[#C5A265]/55 bg-[#FBF6EB]/85 text-[#6E5637]"
            }`}
          >
            <span className="truncate">
              ✦ {w.name}（超出同屏 {maxLiveIframes} 沙箱预算，点击可即时切换挂载）
            </span>
            <button
              type="button"
              onClick={() => handleActivateJsWidget(w.id)}
              style={isModernSurface ? { backgroundColor: "var(--card-accent, #374151)" } : undefined}
              className={`shrink-0 rounded-full px-2.5 py-0.5 text-[11px] font-medium text-white cursor-pointer ${
                isModernSurface
                  ? "hover:opacity-90"
                  : "border border-[#B08A4E]/70 bg-[#9E3B49] text-[#FDF8EE] hover:bg-[#862E3B]"
              }`}
            >
              展开挂载
            </button>
          </div>
        )}
      </div>
    );
  };

  return (
    <>
      {inlineWidgets.length === 0 && unsupportedPlaceholderBanner && (
        <TheaterEmptyOpeningGuard
          guard={unsupportedPlaceholderBanner}
          variant="tavern_compat"
          isDarkSurface={isDarkStage}
        />
      )}
      {parsedPreparedBlocks.map((block, bIdx) => {
        if (block.kind === "widget") {
          return renderInlineWidget(block.widget);
        }
        if (block.grouped.length === 0) return null;
        return (
          <React.Fragment key={`tavern-prose-block-${turnId}-${bIdx}`}>
            {block.grouped.map((item, gIdx) => {
              if (item.kind === "promoted_widget") {
                return renderInlineWidget(item.widget);
              }
              if (item.kind === "html") {
                return (
                  <div
                    key={`tavern-prose-html-${turnId}-${bIdx}-${gIdx}`}
                    className={item.isBlockHtml ? "tavern-prose-column my-2" : "tavern-prose-column"}
                  >
                    <TheaterLightShadowWidget
                      html={resolveHydratedLightHtml(item.compactHtml)}
                      preserveWhitespace={!item.isBlockHtml}
                      stageTheme={stageTheme}
                      cardAccent={cardAccent}
                      sharedStyles={effectiveSharedStyles}
                      onSetInput={onSetInput}
                      className={
                        item.isBlockHtml
                          ? "select-text"
                          : `theater-manuscript-para select-text ${
                              isModernSurface ? "tavern-modern-prose" : ""
                            }`
                      }
                    />
                  </div>
                );
              }
              return (
                <div
                  key={`tavern-prose-${turnId}-${bIdx}-${gIdx}`}
                  className="tavern-prose-column tavern-prose-flow"
                >
                  {item.paragraphs.map((para, pIdx) => {
                    const globalParaIdx = renderedProseParaCounter++;
                    const isActiveReaderPara = activeReaderParagraphIndex === globalParaIdx;
                    const attachedIllustrations = inlineIllustrationMatch.byParagraph.get(globalParaIdx);
                    const hasReadableText = para.replace(/\[cg:[^\]\r\n]+\]/gi, "").trim().length > 0;
                    const illustrationLayoutMode =
                      effectiveTavernTypography.illustrationLayoutMode ?? "illustrated_novel";
                    const illustrationFrameStyle = resolveIllustrationFrameStyle(
                      effectiveTavernTypography.illustrationFrameStyle,
                      activeCard,
                      isDarkStage,
                    );
                    return (
                      <React.Fragment key={`tavern-prose-${turnId}-${bIdx}-${gIdx}-p-${pIdx}`}>
                        <TheaterParagraphInlineMedia
                          illustrations={attachedIllustrations}
                          isModernSurface={isModernSurface}
                          isDarkSurface={isDarkStage}
                          layoutMode={illustrationLayoutMode}
                          frameStyle={illustrationFrameStyle}
                          layoutOverrides={layoutOverrides}
                          figureIndexById={figureIndexById}
                          filterMode="floats"
                          busyId={inlineCgBusyId}
                          onOpenOverlay={onOpenCgOverlay}
                          onRender={onRenderInlineIllustration}
                          onDelete={onDeleteInlineIllustration}
                        />
                        <div
                          data-reader-para={globalParaIdx}
                          className={`group/para theater-reader-para ${
                            isActiveReaderPara ? "theater-reader-para-active" : ""
                          }`}
                        >
                          {onStartReadFromParagraph && hasReadableText && (
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                theaterFoley.playClick("soft");
                                onStartReadFromParagraph(globalParaIdx);
                              }}
                              title="从本段开始朗读"
                              aria-label="从本段开始朗读"
                              className={`theater-para-read-btn ${
                                isActiveReaderPara
                                  ? "opacity-90"
                                  : "opacity-0 group-hover/para:opacity-70 hover:!opacity-100 focus-visible:opacity-100"
                              }`}
                            >
                              <ReaderWaveformIcon
                                active={isActiveReaderPara && readerPlaying}
                                className="h-3 w-3"
                              />
                            </button>
                          )}
                          <p
                            className={`theater-manuscript-para whitespace-pre-wrap select-text ${
                              isModernSurface ? "tavern-modern-prose" : "text-[#2A1F19]"
                            }`}
                          >
                            <TheaterStaticRichText
                              text={para}
                              typography={effectiveTavernTypography}
                              worldbookTerms={activeWorldbookGlossTerms}
                              calmGlossMode={true}
                              isDarkSurface={isDarkStage}
                            />
                          </p>
                        </div>
                        <TheaterParagraphInlineMedia
                          illustrations={attachedIllustrations}
                          isModernSurface={isModernSurface}
                          isDarkSurface={isDarkStage}
                          layoutMode={illustrationLayoutMode}
                          frameStyle={illustrationFrameStyle}
                          layoutOverrides={layoutOverrides}
                          figureIndexById={figureIndexById}
                          filterMode="blocks"
                          busyId={inlineCgBusyId}
                          onOpenOverlay={onOpenCgOverlay}
                          onRender={onRenderInlineIllustration}
                          onDelete={onDeleteInlineIllustration}
                        />
                      </React.Fragment>
                    );
                  })}
                </div>
              );
            })}
          </React.Fragment>
        );
      })}

      <TheaterParagraphInlineMedia
        illustrations={inlineIllustrationMatch.unmatched}
        isModernSurface={isModernSurface}
        isDarkSurface={isDarkStage}
        layoutMode={effectiveTavernTypography.illustrationLayoutMode ?? "illustrated_novel"}
        frameStyle={resolveIllustrationFrameStyle(
          effectiveTavernTypography.illustrationFrameStyle,
          activeCard,
          isDarkStage,
        )}
        layoutOverrides={layoutOverrides}
        figureIndexById={figureIndexById}
        busyId={inlineCgBusyId}
        onOpenOverlay={onOpenCgOverlay}
        onRender={onRenderInlineIllustration}
        onDelete={onDeleteInlineIllustration}
        wrapperClassName="tavern-prose-column tavern-prose-flow space-y-2"
      />

      {/* Centered Wide Inspection Modal for Any Inline Light-Frontend Widget */}
      {expandedInlineWidget && (
        <div
          onClick={() => setExpandedInlineWidget(null)}
          className="fixed inset-0 z-[90] flex items-center justify-center bg-[#231912]/48 p-2.5 backdrop-blur-[2px]"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className={`theater-subpanel flex w-[min(1440px,96vw)] max-h-[94vh] flex-col overflow-hidden rounded-2xl border shadow-[0_22px_54px_rgba(32,20,10,0.34)] ${
              isDarkStage
                ? "border-[rgba(148,163,184,0.28)] bg-[#1B1D22] text-[#E5E7EB]"
                : "border-[#C5A265]/75 bg-[#FAF4E8]"
            }`}
          >
            <div
              className={`flex items-center justify-between border-b px-4 py-2.5 text-[12.5px] ${
                isDarkStage
                  ? "border-[rgba(148,163,184,0.22)] bg-[#17191E] text-[#F3F4F6]"
                  : "border-[#DFC9A1] bg-[#F4EBD7] text-[#3B2C1D]"
              }`}
            >
              <div className="flex items-center gap-2 font-semibold">
                <span className={isDarkStage ? "text-[var(--card-accent,#D8B986)]" : "text-[#B08A4E]"}>✦</span>
                <span>{expandedInlineWidget.name}</span>
              </div>
              <div className="flex items-center gap-2">
                {!expandedInlineWidget.isStaticLightHtml && (
                  <button
                    type="button"
                    onClick={() => handleReloadWidget(expandedInlineWidget.id)}
                    className={`rounded border px-2 py-0.5 text-[11px] cursor-pointer ${
                      isDarkStage
                        ? "border-white/20 bg-white/8 text-[#E5E7EB] hover:bg-white/15"
                        : "border-[#C5A265]/60 bg-[#FAF5EA] text-[#5C4426] hover:bg-[#EFE2C6]"
                    }`}
                  >
                    ↻ 重载
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setExpandedInlineWidget(null)}
                  className={`rounded border px-2.5 py-0.5 text-[11px] cursor-pointer ${
                    isDarkStage
                      ? "border-white/20 bg-white/8 text-[#E5E7EB] hover:bg-white/15"
                      : "border-[#C5A265]/60 bg-[#FAF5EA] text-[#5C4426] hover:bg-[#EFE2C6]"
                  }`}
                >
                  关闭 (Esc)
                </button>
              </div>
            </div>
            <div
              className={`flex-1 min-h-0 overflow-y-auto ${
                expandedInlineWidget.isStaticLightHtml ? "p-4" : "p-0"
              }`}
            >
              {expandedInlineWidget.isStaticLightHtml ? (
                <TheaterLightShadowWidget
                  html={resolveHydratedLightHtml(expandedInlineWidget.html)}
                  title={expandedInlineWidget.name}
                  stageTheme={stageTheme}
                  cardAccent={cardAccent}
                  sharedStyles={effectiveSharedStyles}
                  onSetInput={onSetInput}
                />
              ) : (
                <TheaterHtmlWidget
                  sessionId={sessionId}
                  widget={expandedInlineWidget}
                  seed={widgetSeedContext}
                  sharedStyles={prepared.sharedStyles}
                  minHeight={560}
                  maxHeight={16000}
                  reloadVersion={reloadCounts[expandedInlineWidget.id] ?? 0}
                  onUpdateStatData={onUpdateStatData}
                  onSetMessage={onSetMessage}
                  onCreateMessages={onCreateMessages}
                  onSendText={onSendText}
                  onSetInput={onSetInput}
                  onNotice={onNotice}
                  onFallbackToGrimoire={onSwitchToGrimoireMode}
                  onSessionUpdated={onSessionUpdated}
                  onWorldbooksUpdated={onWorldbooksUpdated}
                  onGlobalVarsUpdated={onGlobalVarsUpdated}
                  onPresetUpdated={onPresetUpdated}
                  onCardUpdated={onCardUpdated}
                  onGlobalRegexUpdated={onGlobalRegexUpdated}
                  onTriggerContinue={onTriggerContinue}
                />
              )}
            </div>
          </div>
        </div>
      )}

      {/* Universal Status Bar below prose: show when card has no native status widget OR user explicitly opted in */}
      {!isLiveStreamingTurn &&
        showUniversalStatusBar &&
        universalStatusBar &&
        (effectiveStatusWidgets.length === 0 ||
          (universalStatusExplicitOptIn ?? Boolean(universalStatusBar.config?.enabled))) && (
          <TheaterUniversalStatusBar
            {...universalStatusBar}
            isDarkSurface={isDarkStage}
            isModernSurface={isModernSurface}
            className="tavern-prose-column mt-3 mb-2"
          />
        )}

      {/* Frameless, Default-Expanded Inline Card Status Panel (TavernCompat native parity) */}
      {showFramelessStatusSection && activeStatusWidget ? (
        !anyModalIframeOpen ? (
          <div
            data-testid="tavern-frameless-status-panel"
            onClick={(e) => e.stopPropagation()}
            className="group/widget relative pt-6 mb-2 w-full font-sans tracking-normal"
          >
            {/* Zero-flow-height hover/focus micro-bar anchored cleanly above the status panel's top-right edge */}
            <div className="pointer-events-none relative z-10 h-0 w-full overflow-visible">
              <div
                data-testid="status-widget-external-bar"
                style={
                  statusContentInsetRight > 0
                    ? { right: `${statusContentInsetRight}px` }
                    : undefined
                }
                className={`pointer-events-auto absolute right-0 bottom-0 inline-flex items-center gap-1 rounded-full border px-1.5 py-[1px] text-[10px] leading-[1.35] shadow-sm transition-opacity duration-150 ${
                  activeStatusHasDiagWarning
                    ? "opacity-95"
                    : "opacity-0 max-sm:opacity-80 [@media(hover:none)]:opacity-80 group-hover/widget:opacity-100 focus-within:opacity-100"
                } ${
                  isModernSurface
                    ? isDarkStage
                      ? "border-[var(--card-border,rgba(148,163,184,0.22))] bg-[#1B1D22]/92 text-[#D1D5DB]"
                      : "border-[var(--card-border,rgba(148,163,184,0.28))] bg-white/95 text-[#4B5563]"
                    : "border-[#C5A265]/40 bg-[#FAF5EA]/92 text-[#5C4426]"
                }`}
              >
                {statusWidgets.length > 1 ? (
                  <div
                    role="tablist"
                    aria-label="卡内状态面板切换"
                    className="inline-flex items-center gap-0.5"
                  >
                    {statusWidgets.map((w, sIdx) => {
                      const isActiveTab = sIdx === clampedStatusIdx;
                      return (
                        <button
                          key={`tavern-status-tab-${w.id}-${sIdx}`}
                          type="button"
                          role="tab"
                          aria-selected={isActiveTab}
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setActiveStatusWidgetIdx(sIdx);
                          }}
                          className={`max-w-[120px] truncate rounded-full px-1.5 py-0.5 cursor-pointer transition-colors ${
                            isActiveTab
                              ? isModernSurface
                                ? isDarkStage
                                  ? "bg-white/15 font-semibold text-white"
                                  : "bg-black/8 font-semibold text-[#111827]"
                                : "bg-[#38487E] font-medium text-[#FDF8EE]"
                              : isDarkStage
                                ? "text-[#CBD5E1] hover:bg-white/10"
                                : isModernSurface
                                  ? "text-[#4B5563] hover:bg-black/5"
                                  : "text-[#5C4426] hover:bg-[#EFE2C6]"
                          }`}
                        >
                          {w.name}
                        </button>
                      );
                    })}
                  </div>
                ) : (
                  <span className="max-w-[140px] truncate px-1 opacity-80">
                    {activeStatusWidget.name}
                  </span>
                )}
                {remainingIframeSlots > 0 && (
                  <button
                    type="button"
                    onClick={() => handleReloadWidget(activeStatusWidget.id)}
                    className={`rounded-full px-1.5 py-0.5 cursor-pointer ${
                      isDarkStage
                        ? "hover:bg-white/10"
                        : isModernSurface
                          ? "hover:bg-black/5"
                          : "hover:bg-[#EFE2C6]"
                    }`}
                    title="重新挂载状态面板"
                    aria-label="重新挂载状态面板"
                  >
                    ↻
                  </button>
                )}
                {frontispieceStatusBlocks.length > 0 && (
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      onChangeDossierView("grimoire");
                    }}
                    className={`rounded-full px-1.5 py-0.5 cursor-pointer ${
                      isDarkStage
                        ? "text-[#D8C5A0] hover:bg-white/10"
                        : isModernSurface
                          ? "text-[#6B7280] hover:bg-black/5 hover:text-[#111827]"
                          : "text-[#7A2A34] hover:bg-[#EFE2C6]"
                    }`}
                    title="切换为结构化羊皮纸状态档案"
                  >
                    羊皮纸档案
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("brass");
                    onOpenWideStatusModal();
                  }}
                  className={`rounded-full px-1.5 py-0.5 font-medium cursor-pointer ${
                    isModernSurface
                      ? "text-[var(--card-accent-ink,#374151)] hover:bg-black/5"
                      : isDarkStage
                        ? "text-[#C9B3E6] hover:bg-white/10"
                        : "text-[#38487E] hover:bg-[#ECE8F4]"
                  }`}
                  title="在宽幅视窗中展开查看"
                  aria-label="在宽幅视窗中展开查看"
                >
                  宽幅视窗 ⤢
                </button>
              </div>
            </div>

            {remainingIframeSlots > 0 ? (
              <TheaterHtmlWidget
                sessionId={sessionId}
                key={`tavern-status-widget-${activeStatusWidget.id}-${clampedStatusIdx}-${turnId}`}
                widget={activeStatusWidget}
                seed={widgetSeedContext}
                sharedStyles={prepared.sharedStyles}
                minHeight={180}
                maxHeight={16000}
                reloadVersion={reloadCounts[activeStatusWidget.id] ?? 0}
                onContentBoundsChange={({ contentInsetRight }) => {
                  const safeInset =
                    Number.isFinite(contentInsetRight) && contentInsetRight > 0
                      ? Math.round(contentInsetRight)
                      : 0;
                  setStatusContentInsetRight((prev) =>
                    prev === safeInset ? prev : safeInset,
                  );
                }}
                onDiagnosticsChange={(diag) => {
                  const count =
                    diag.scriptErrors.length + (diag.tauriLeakDetected ? 1 : 0);
                  setWidgetDiagCounts((prev) =>
                    (prev[activeStatusWidget.id] ?? 0) === count
                      ? prev
                      : { ...prev, [activeStatusWidget.id]: count },
                  );
                }}
                onUpdateStatData={onUpdateStatData}
                onSetMessage={onSetMessage}
                onCreateMessages={onCreateMessages}
                onSendText={onSendText}
                onSetInput={onSetInput}
                onNotice={onNotice}
                onFallbackToGrimoire={onSwitchToGrimoireMode}
                onRequestReload={() => handleReloadWidget(activeStatusWidget.id)}
                onRequestExpand={onOpenWideStatusModal}
                onSessionUpdated={onSessionUpdated}
                onWorldbooksUpdated={onWorldbooksUpdated}
                onGlobalVarsUpdated={onGlobalVarsUpdated}
                onPresetUpdated={onPresetUpdated}
                onCardUpdated={onCardUpdated}
                onGlobalRegexUpdated={onGlobalRegexUpdated}
                onTriggerContinue={onTriggerContinue}
              />
            ) : activeStatusWidgetCanShadowFallback ? (
              <TheaterLightShadowWidget
                html={resolveHydratedLightHtml(activeStatusWidget.html)}
                title={activeStatusWidget.name}
                stageTheme={stageTheme}
                cardAccent={cardAccent}
                sharedStyles={effectiveSharedStyles}
                onSetInput={onSetInput}
              />
            ) : (
              <div
                className={`flex items-center justify-between gap-2 rounded-lg border border-dashed px-3 py-2 text-[11.5px] ${
                  isModernSurface
                    ? isDarkStage
                      ? "border-[var(--card-border,rgba(148,163,184,0.28))] bg-[#1F2229]/85 text-[#D1D5DB]"
                      : "border-[var(--card-border,rgba(148,163,184,0.34))] bg-[var(--card-tint,rgba(107,114,128,0.05))] text-[#4B5563]"
                    : "border-[#C5A265]/55 bg-[#FBF6EB]/85 text-[#6E5637]"
                }`}
              >
                <span className="truncate">
                  ✦ {activeStatusWidget.name}（超出同屏 {maxLiveIframes} 沙箱预算，点击可即时切换挂载）
                </span>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setStatusWidgetPrioritized(true);
                  }}
                  style={isModernSurface ? { backgroundColor: "var(--card-accent, #374151)" } : undefined}
                  className={`shrink-0 rounded-full px-2.5 py-0.5 text-[11px] font-medium text-white cursor-pointer ${
                    isModernSurface
                      ? "hover:opacity-90"
                      : "border border-[#B08A4E]/70 bg-[#9E3B49] text-[#FDF8EE] hover:bg-[#862E3B]"
                  }`}
                >
                  展开挂载
                </button>
              </div>
            )}
          </div>
        ) : wideWidgetModalOpen ? (
          <div className="tavern-prose-column mt-3 font-sans text-[11.5px] opacity-65">
            卡内状态面板已在宽幅视窗中打开。
          </div>
        ) : null
      ) : hasFooterContent && !dockedStatusIframeActive ? (
        /* Collapsible Structured Status Dossier (pure-MVU cards without HTML status panels, or explicit `羊皮纸档案` view) */
        <TheaterStatusDossierFooter
          turnId={turnId}
          variant="tavern_compat"
          isDarkSurface={isDarkStage}
          isModernSurface={isModernSurface}
          statusBlocks={frontispieceStatusBlocks}
          totalStatusFields={totalFrontispieceStatusFields}
          statusExpanded={statusExpanded}
          onToggleStatusExpanded={onToggleStatusExpanded}
          onOpenWideStatusModal={onOpenWideStatusModal}
          hasStatusWidgets={statusWidgets.length > 0}
          statusWidgetTitle={
            statusWidgets.length > 1
              ? `${activeStatusWidget?.name ?? "卡内面板"} 等 ${statusWidgets.length} 项`
              : statusWidgets[0]?.name
          }
          staleMvu={
            (widgetSeedContext.currentMessageId ?? 0) > 0 &&
            Boolean(activeNodeStatData && Object.keys(activeNodeStatData).length > 0) &&
            !/<UpdateVariable[\s\S]*?<\/UpdateVariable>/i.test(rawSource)
          }
          dossierView={dossierView}
          onChangeDossierView={onChangeDossierView}
        />
      ) : null}
    </>
  );
};
