import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const src = (...parts) => readFileSync(join(webRoot, "src", ...parts), "utf8");

const files = {
  app: src("App.tsx"),
  audioLease: src("Service", "audioSurfaceLease.ts"),
  audioSink: src("Service", "useCompanionAudio.ts"),
  chatPanel: src("UI", "ChatPanel.tsx"),
  controller: src("Service", "useCompanionChatController.ts"),
  interactions: src("Service", "useCompanionInteractions.ts"),
  commandBus: src("Service", "commandBus.ts"),
  companionBeatEvents: src("Service", "companionBeatEvents.ts"),
  eventBus: src("Service", "eventBus.ts"),
  eventBridge: src("Service", "useCompanionEventBridge.ts"),
  motionLabels: src("Service", "motionLabels.ts"),
  mascotCanvas: src("components", "MascotCanvas.tsx"),
  managedWindow: src("Service", "useManagedWindowController.ts"),
  objectRuntime: src("Service", "objectRuntimeState.ts"),
  platform: src("UI", "DialoguePlatform.tsx"),
  registry: src("UI", "stardust", "moduleRegistry.tsx"),
  rail: src("UI", "stardust", "StardustRail.tsx"),
  stardust: src("UI", "StardustConversation.tsx"),
  stardustSettings: src("UI", "ConversationSettings.tsx"),
  stardustAudio: src("Service", "stardustAudioEvents.ts"),
  stardustAudioBridge: src("Service", "useStardustAudioBridge.ts"),
  conversationBeatEvents: src("Service", "conversationBeatEvents.ts"),
  conversationSession: src("Service", "conversationSession.ts"),
  settings: src("UI", "Settings", "SettingsTabCompanion.tsx"),
  speechBubble: src("UI", "SpeechBubble.tsx"),
  tts: src("Service", "tts.ts"),
  voice: src("Service", "useCompanionVoice.ts"),
  windowShell: src("Service", "useWindowShell.ts"),
  windowControls: src("UI", "WindowControls.tsx"),
};

const violations = [];

// Backend prompt ownership is part of the same product boundary as the UI.
const coreService = (owner, ...parts) => readFileSync(
  join(webRoot, "..", "crates", "core", "src", "service", owner, ...parts),
  "utf8",
);
const productionPromptSource = (owner, name) => coreService(owner, name).split("#[cfg(test)]\nmod tests")[0];
const lumosBuilder = productionPromptSource("dialogue", "prompt_builder.rs");
const lumosContract = productionPromptSource("dialogue", "prompt_contract.rs");
const conversationBuilder = productionPromptSource("stardust/conversation", "prompt_builder.rs");
const conversationContract = productionPromptSource("stardust/conversation", "prompt_contract.rs");
const lumosService = coreService("dialogue", "service.rs");
const conversationService = coreService("stardust/conversation", "service.rs");
if (
  /ConversationPreparedContext|config\.stardust|CONVERSATION_NO_TOOLS_CONTRACT/.test(lumosBuilder + lumosContract)
  || !lumosContract.includes("Lumos 日常交谈 Spoken Beat 输出协议")
  || !lumosBuilder.includes('"character_knowledge": lore_entries')
  || /"world_book":/.test(lumosBuilder)
  || /domain::stardust::conversation|JsonConversationSessionStore|conversation_store/.test(lumosService)
) {
  violations.push("Lumos execution must own daily state/memory without Stardust conversation storage or policy");
}
if (
  /MemoryContext|CompanionStateSnapshot|render_dynamic_state|offline_travel_bridge|with_handbook_reference|discovery_prompt_cue/.test(conversationBuilder)
  || !conversationBuilder.includes("ConversationPromptContract::new")
  || !conversationBuilder.includes("context.trusted_director_instruction()")
  || !conversationContract.includes("CONVERSATION_NO_TOOLS_CONTRACT")
  || /REQUEST_INTERPRETATION_POLICY|LumosPromptContract/.test(conversationContract)
  || !conversationService.includes("build_conversation_prompt")
  || /MemoryService|AgentProfileStore|AgentRuntimePort|OfflineTravelBridge|discovery_memory/.test(conversationService)
) {
  violations.push("Stardust conversation must use its own constructor, storage and model route without Lumos state or tool executor dependencies");
}

const protocolIdStart = files.commandBus.indexOf("const randomUuid");
const protocolIdEnd = files.commandBus.indexOf("export const dispatchProtocolCommand", protocolIdStart);
const protocolIdSource = protocolIdStart >= 0
  ? files.commandBus.slice(protocolIdStart, protocolIdEnd >= 0 ? protocolIdEnd : undefined)
  : "";
if (
  !protocolIdSource
  || !/cryptoApi\?\.randomUUID/.test(protocolIdSource)
  || !/cryptoApi\.getRandomValues/.test(protocolIdSource)
  || /Date\.now|commandCounter|\bcounter\b/i.test(protocolIdSource)
) {
  violations.push("client protocol IDs must use Web Crypto UUID entropy, never per-WebView time/counter state");
}

if (!/\| "turn_timeout";/.test(files.commandBus)) {
  violations.push("Stardust timeout cancellation must use the dedicated zero-impact turn_timeout wire kind");
}

const removedClassificationPattern = /ConversationInputMode|inputMode|角色内|场外|导演/;
for (const name of ["chatPanel", "controller", "settings"]) {
  if (removedClassificationPattern.test(files[name])) {
    violations.push(`${name} still exposes a removed per-turn Stardust classification`);
  }
}

if (!/onSend:\s*\(\)\s*=>\s*void/.test(files.chatPanel)) {
  violations.push("main chat send callback must be parameterless and companion-owned");
}
if (!/dialogueSessionId:\s*string/.test(files.controller) || /\brp\s*:/.test(files.controller)) {
  violations.push("main companion controller must use its dialogue session without constructing Stardust context");
}
if (
  !/Dialogue dispatch requires a canonical explicit sessionId/.test(files.commandBus)
  || !/sessionId:\s*runtimeConfig\.companion\.session_id/.test(files.interactions)
  || /commandBus\.sendDialogueText/.test(files.mascotCanvas)
) {
  violations.push("every companion dialogue source must carry the configured canonical session instead of using an implicit default");
}
if (/\b(?:defaultMode|voiceNarration)\b/.test(files.tts + files.settings)) {
  violations.push("removed default-mode or narration-voice configuration remains in Web types/settings");
}
if (
  !/expansionBias/.test(files.settings)
  || !/语义判断/.test(files.settings)
  || /runtimeConfig\.stardust|StardustConfig|篇章设置/.test(files.settings)
) {
  violations.push("Lumos daily dialogue must own semantic Companion depth without Stardust policy state");
}
if (
  !/config\.stardust/.test(files.stardustSettings)
  || !/篇章设置/.test(files.stardustSettings)
  || !/voiceEnabled/.test(files.stardustSettings)
  || !/只影响演绎篇章/.test(files.stardustSettings)
  || !/ConversationSettings/.test(files.stardust)
) {
  violations.push("dedicated Stardust chapter settings must own Stardust pacing and voice state independently");
}
const stardustAudioHandler = files.stardustAudioBridge;
if (
  /handleStardustAudioEvent|StardustPlaybackTracker|stardustSurface|takeStardustAudioSegment/.test(files.eventBridge)
  || !/payload\.surface_mode === "stardust"/.test(files.eventBridge)
  || !/useStardustAudioBridge\(\{/.test(files.app)
  || !/listenObjectEvents\(\(event\) =>/.test(files.stardustAudioBridge)
) {
  violations.push("Lumos must reject Stardust events; Stardust must own the separately wired Stardust audio bridge");
}
if (
  /voicePreference|readVoiceEnabledPreference|subscribeVoiceEnabledPreference/.test(files.stardust)
  || !/config\.stardust\.voiceEnabled/.test(files.stardust)
  || /voiceEnabledRef/.test(stardustAudioHandler)
) {
  violations.push("Stardust speech enablement must be independent from the desktop Companion voice preference");
}
if (
  !/payload\.event !== "companion_beat"/.test(files.companionBeatEvents)
  || !/elaina\.companion-beat\.v1/.test(files.companionBeatEvents)
  || !/payload\.owner !== "stardust"/.test(files.conversationBeatEvents)
  || !/payload\.subsystem !== "conversation"/.test(files.conversationBeatEvents)
  || !/engine\.stardust\.conversation/.test(files.conversationBeatEvents)
) {
  violations.push("Companion and Stardust object-event decoders must reject each other's wire schemas");
}

if (!/DEFAULT_STARDUST_SESSION_ID\s*=\s*"stardust\.default"/.test(files.conversationSession)) {
  violations.push("dedicated Stardust surface must use the explicit stardust.default session boundary");
}
if (
  !/activeBranchId/.test(files.conversationSession)
  || !/selectedAlternativeIds/.test(files.conversationSession)
  || /candidate\.selected/.test(files.conversationSession)
) {
  violations.push("Stardust restoration must project the active branch's selectedAlternativeIds only");
}

if (
  !/nonEmptyString\(rawBeat\.sessionId\)/.test(files.conversationBeatEvents)
  || !/nonEmptyString\(rawBeat\.turnId\)/.test(files.conversationBeatEvents)
  || /rawBeat\.mode/.test(files.conversationBeatEvents)
  || /payload\.(?:sessionId|turnId|mode)/.test(files.conversationBeatEvents)
) {
  violations.push("Stardust beat route must be mandatory on the beat; transitional payload fallbacks are forbidden");
}
if (
  !/event\.correlation_id !== expected\.turnId/.test(files.conversationBeatEvents)
  || !/parsed\.route\.sessionId !== expected\.sessionId/.test(files.conversationBeatEvents)
  || !/parsed\.route\.turnId !== expected\.turnId/.test(files.conversationBeatEvents)
) {
  violations.push("Stardust live-beat matching must validate correlation, session, turn, and surface mode");
}
if (!/export \{ matchStardustBeatEvent, parseConversationBeatEvent \} from "\.\/conversationBeatEvents"/.test(files.eventBus)) {
  violations.push("eventBus must expose the strict shared Stardust beat decoder to UI listeners");
}
if (
  !/export const listenObjectEvents/.test(files.eventBus)
  || !/const unObject = await listenObjectEvents/.test(files.eventBus)
  || !/listenObjectEvents\(\(event\) =>/.test(files.stardust)
  || /safeListen<ObjectEventEnvelope>/.test(files.stardust)
) {
  violations.push("companion and Stardust surfaces must share JSON-safe validated object-event decoding");
}
if (
  !/const \[listenerReady, setListenerReady\] = useState\(false\)/.test(files.stardust)
  || !/listenerReadyRef\.current = true/.test(files.stardust)
  || !/listenerReadyRef\.current = false/.test(files.stardust)
  || !/!listenerReadyRef\.current/.test(files.stardust)
  || !/disabled=\{sending \|\| !listenerReady/.test(files.stardust)
) {
  violations.push("Stardust input must remain disabled until the object-event listener is registered and reset readiness on cleanup");
}

if (
  !/onBusyChange\?: \(busy: boolean\) => void/.test(files.stardust)
  || !/const busy = sending \|\| cancelling/.test(files.stardust)
  || !/onBusyChange\?\.\(busy\)/.test(files.stardust)
  || !/onBusyChange\?\.\(false\)/.test(files.stardust)
  || !/<Conversation sessionId=\{DEFAULT_STARDUST_SESSION_ID\} onBusyChange=\{onBusyChange\} \/>/.test(files.registry)
) {
  violations.push("the Stardust child must report active/cancelling state to its platform owner and clear it on unmount");
}

const stardustAudioMatcherSource = files.stardustAudio;
if (
  /useCompanionAudio|playWav\(/.test(files.stardust)
  || !/event\.source !== "engine\.multimodal"/.test(stardustAudioMatcherSource)
  || !/tts_segment_synthesized/.test(stardustAudioMatcherSource)
  || !/payload\.surface_mode !== "stardust"/.test(stardustAudioMatcherSource)
  || !/payload\.session_id !== expected\.sessionId/.test(stardustAudioMatcherSource)
  || !/payload\.turn_id !== expected\.turnId/.test(stardustAudioMatcherSource)
  || !/payload\.speech_id !== expected\.speechId/.test(stardustAudioMatcherSource)
  || !/event\.correlation_id !== expected\.speechId/.test(stardustAudioMatcherSource)
  || !/Number\.isSafeInteger\(sequence\)/.test(stardustAudioMatcherSource)
  || !/playedEventIds\.has\(eventId\)/.test(stardustAudioMatcherSource)
  || !/playedEventIds\.add\(eventId\)/.test(stardustAudioMatcherSource)
  || !/Number\.isSafeInteger\(pauseAfterMs\)/.test(stardustAudioMatcherSource)
  || !/handleStardustAudioEvent/.test(files.stardustAudioBridge)
  || !/takeStardustAudioSegment/.test(files.stardustAudioBridge)
  || !/audio\.playWav\(queued\.wavPath/.test(files.stardustAudioBridge)
  || !/surface: "stardust"/.test(files.stardustAudioBridge)
  || !/enqueueOrderedSpeechSegment/.test(files.stardustAudioBridge)
) {
  violations.push("Stardust speech must be routed, ordered, and deduplicated through the main window's single audio sink");
}
if (
  !/export interface StardustAudioSurfaceLease/.test(files.audioLease)
  || !/authorizeTurn: \(sessionId: string, turnId: string\) => boolean/.test(files.audioLease)
  || !/export const readStardustAudioGrant/.test(files.audioLease)
  || !/export const subscribeStardustAudioGrant/.test(files.audioLease)
  || !/lease\?\.token !== token/.test(files.audioLease)
  || !/parseAudioSurfaceLeaseValue\(value\) !== "stardust"/.test(files.audioLease)
  || !/const isOwner = \(\) => \{[\s\S]*?readRawLease\(\)/.test(files.audioLease)
  || !/surface\?: AudioSurfaceOwner/.test(files.audioSink)
  || !/stardustGrantToken\?: string/.test(files.audioSink)
  || !/readStardustAudioGrant\(\)/.test(files.audioSink)
  || !/ownsPlaybackEntry\(next\.callbacks\)/.test(files.audioSink)
  || !/scope: AudioPlaybackSurfaceScope = "companion"/.test(files.audioSink)
  || !/audioLeaseRef\.current\?\.isOwner\(\) !== true/.test(files.stardust)
  || !/lease\.subscribe\(\(owned\)/.test(files.stardust)
  || !/audioLease\?\.authorizeTurn\(sessionId, turnId\)/.test(files.stardust)
  || !/startDialogueTextTracked\([\s\S]*?\(turnId\) =>/.test(files.stardust)
  || !/readAudioSurfaceOwner\(\) !== "companion"/.test(files.voice)
  || !/readStardustAudioGrant\(\)/.test(files.stardustAudioBridge)
  || !/grant\?\.sessionId !== sessionId/.test(files.stardustAudioBridge)
  || !/stardustGrantToken: active\.grantToken/.test(files.stardustAudioBridge)
  || !/if \(activeSpeechOperationIdRef\.current !== effect\.operationId\) return;/.test(files.eventBridge)
) {
  violations.push("audio playback must be fenced at the final sink by a token-owned cross-Webview surface lease");
}
if (
  /handoffExistingLock/.test(files.controller)
  || /handoffExistingLock/.test(files.eventBridge)
  || !/const submissionLockOwnerRef = useRef<string \| null>\(null\)/.test(files.controller)
  || !/reserveSubmissionLock = useCallback/.test(files.controller)
  || !/releaseSubmissionLock = useCallback/.test(files.controller)
  || !/submissionLockOwnerRef\.current !== handoffToken/.test(files.controller)
  || !/if \(handoffToken !== undefined\) return false/.test(files.controller)
  || !/const activeAsrRef = useRef<ActiveAsrOperation \| null>\(null\)/.test(files.eventBridge)
  || !/const operationId = objectOperationId\(event\)/.test(files.eventBridge)
  || !/active\.operationId !== operationId[\s\S]*?active\.sessionId !== currentSessionId/.test(files.eventBridge)
  || !/handoffLockToken: active\.operationId/.test(files.eventBridge)
  || !/releaseSubmissionLockRef\.current\(previousAsr\.operationId\)/.test(files.eventBridge)
  || !/reserveSubmissionLock,\s*releaseSubmissionLock,\s*submitUserPrompt/.test(files.app)
) {
  violations.push("ASR-to-dialogue submission must hand off one exact operation/session-owned lock and reject stale terminals");
}
if (
  !/WebviewWindow\.getByLabel\(id\)/.test(files.managedWindow)
  || !/const \[isResolved, setIsResolved\] = useState\(false\)/.test(files.managedWindow)
  || !/lifecycleRevisionRef\.current === reconciliationRevision/.test(files.managedWindow)
  || !/platformWindowResolved: platformWindow\.isResolved/.test(files.windowShell)
  || !/stardustSurfaceResolved: platformWindowResolved/.test(files.app)
  || !/stardustSurfaceResolvedRef/.test(files.stardustAudioBridge)
  || !/stardustSurfaceResolvedRef\.current && !stardustSurfaceOpenRef\.current/.test(files.stardustAudioBridge)
) {
  violations.push("a main-Webview reload must reconcile the already-open Stardust window before accepting or cancelling routed audio");
}

const takeAudioFixture = (event, expected, playedEventIds) => {
  const payload = event.payload ?? {};
  const eventName = typeof payload.event === "string" ? payload.event : "";
  if (event.source !== "engine.multimodal" || event.status !== "delta") return null;
  if (eventName !== "tts_segment_synthesized") return null;
  if (
    payload.surface_mode !== "stardust"
    || payload.session_id !== expected.sessionId
    || payload.turn_id !== expected.turnId
    || payload.speech_id !== expected.speechId
    || event.correlation_id !== expected.speechId
  ) return null;
  if (!payload.wav_path || !Number.isSafeInteger(payload.sequence) || payload.sequence < 1 || playedEventIds.has(event.id)) return null;
  playedEventIds.add(event.id);
  return { wavPath: payload.wav_path, sequence: payload.sequence };
};
const conversationAudioFixture = {
  id: "audio-conversation-1",
  source: "engine.multimodal",
  status: "delta",
  correlation_id: "speech-conversation-1",
  payload: {
    event: "tts_segment_synthesized",
    surface_mode: "stardust", owner: "stardust", subsystem: "conversation",
    session_id: "stardust.default",
    turn_id: "turn-conversation-1",
    speech_id: "speech-conversation-1",
    sequence: 1,
    pause_after_ms: 180,
    wav_path: "conversation-segment.wav",
  },
};
const conversationAudioSeen = new Set();
const expectedConversationAudioRoute = {
  sessionId: "stardust.default",
  turnId: "turn-conversation-1",
  speechId: "speech-conversation-1",
};
const mismatchedAudioFixtures = [
  { ...conversationAudioFixture, source: "engine.dialogue" },
  { ...conversationAudioFixture, payload: { ...conversationAudioFixture.payload, surface_mode: "companion" } },
  { ...conversationAudioFixture, payload: { ...conversationAudioFixture.payload, session_id: "other" } },
  { ...conversationAudioFixture, payload: { ...conversationAudioFixture.payload, turn_id: "other" } },
  { ...conversationAudioFixture, payload: { ...conversationAudioFixture.payload, speech_id: "speech-other" } },
  { ...conversationAudioFixture, correlation_id: "speech-other" },
  { ...conversationAudioFixture, payload: { ...conversationAudioFixture.payload, sequence: 0 } },
];
if (
  mismatchedAudioFixtures.some((event) => takeAudioFixture(event, expectedConversationAudioRoute, conversationAudioSeen) !== null)
  || takeAudioFixture(conversationAudioFixture, expectedConversationAudioRoute, conversationAudioSeen)?.wavPath !== "conversation-segment.wav"
  || takeAudioFixture(conversationAudioFixture, expectedConversationAudioRoute, conversationAudioSeen) !== null
) {
  violations.push("Stardust speech route policy must reject every mismatched surface/session/turn/speech/sequence and accept one matching event once");
}

if (
  !/event\.payload\?\.surface_mode === "stardust"/.test(files.stardust)
  || !/event\.payload\?\.session_id === sessionId/.test(files.stardust)
  || !/commandBus\.cancelSpeech\(activeSpeech\.speechId, activeSpeech\.turnId\)/.test(files.stardust)
  || !/speechTerminalStatus === "failed" \|\| speechTerminalStatus === "cancelled"/.test(files.stardust)
) {
  violations.push("Stardust terminal settlement and cancellation must share the stardust surface/session route without creating a second audio sink");
}

const escapeHandlerStart = files.platform.indexOf("const handleKeyDown = (event: KeyboardEvent)");
const escapeHandlerEnd = files.platform.indexOf("window.addEventListener", escapeHandlerStart);
const escapeHandlerSource = escapeHandlerStart >= 0
  ? files.platform.slice(escapeHandlerStart, escapeHandlerEnd >= 0 ? escapeHandlerEnd : undefined)
  : "";
if (
  !/id: "conversation"[^\n]*lockNavigationWhileBusy: true/.test(files.registry)
  || !/const navigationLocked = locksNavigation\(busyViews\)/.test(files.platform)
  || !/if \(locksNavigation\(busyRef\.current\)\) return/.test(files.platform)
  || !/if \(busyRef\.current\.size > 0\) \{ event\.stopImmediatePropagation\(\); return; \}/.test(escapeHandlerSource)
  || !/data-conversation-navigation="back" disabled=\{navigationLocked\}/.test(files.platform)
  || !/<StardustRail [^>]*locked=\{navigationLocked\}/.test(files.platform)
  || !/disabled=\{locked\}/.test(files.rail)
  || !/const closeLocked = busyViews\.size > 0/.test(files.platform)
  || !/closeDisabled=\{closeLocked\}/.test(files.platform)
  || !/data-stardust-navigation=\{module\.id\}/.test(files.platform)
  || !/const closePlatform = async \(\) => \{\s*if \(busyRef\.current\.size > 0\) return;/.test(files.platform)
) {
  violations.push("an active Stardust turn must block rail, back, close, and Escape navigation so the listener cannot unmount mid-turn");
}

const nativeCloseGuardStart = files.platform.indexOf("getCurrentWebviewWindow().onCloseRequested");
const nativeCloseGuardEnd = files.platform.indexOf("}).then", nativeCloseGuardStart);
const nativeCloseGuardSource = nativeCloseGuardStart >= 0
  ? files.platform.slice(nativeCloseGuardStart, nativeCloseGuardEnd >= 0 ? nativeCloseGuardEnd : undefined)
  : "";
if (
  !/if \(busyRef\.current\.size === 0\) return;/.test(nativeCloseGuardSource)
  || !/event\.preventDefault\(\)/.test(nativeCloseGuardSource)
  || !/busyRef\.current = next;/.test(files.platform)
) {
  violations.push("native WebView close must be prevented during Stardust chapter execution or an owned settings/resource write");
}

// The shell renders only from the module registry, and every view is a lazily
// imported chunk.
const moduleRows = [...files.registry.matchAll(/\{ id: "([a-z]+)", area: "(workshop|turbulence)"[^\n]*\}/g)];
const moduleIds = moduleRows.map((row) => row[1]);
const viewDefinitions = files.registry.match(/^const \w+View = view\("[a-z]+", \(\) => import\("\.\.\/Stardust\w+"\)/gm) ?? [];
const workspaceImport = /^import (?!type )[^;]*from "\.\.?\/(Stardust(?:Chat|Resource|Drawing|Agent|Code|Activities)Workspace|StardustGlobalSettings|StardustConversation)"/m;
if (
  moduleIds.length !== 11
  || new Set(moduleIds).size !== moduleIds.length
  || moduleRows.filter((row) => row[2] === "workshop").length !== 9
  || moduleRows.filter((row) => row[2] === "turbulence").length !== 2
  || viewDefinitions.length !== 9
  || workspaceImport.test(files.registry)
  || workspaceImport.test(files.platform)
  || workspaceImport.test(files.rail)
  || /"(chat|translation|drawing|agent|code|files|knowledge|notes|settings|conversation|activities)"/.test(files.platform + files.rail)
  || !/STARDUST_MODULES\.filter\(\(module\) => module\.area === area\)/.test(files.rail)
  || !/data-stardust-navigation=\{item\.id\}/.test(files.rail)
  || !/STARDUST_VIEWS\.map\(/.test(files.platform)
  || !/<Suspense fallback=/.test(files.platform)
) {
  violations.push("the Stardust shell must render areas, tools and lazily imported views only from the module registry");
}

const navigationAllowed = (view, busy) => !(view === "conversation" && busy);
if (
  navigationAllowed("conversation", true)
  || !navigationAllowed("conversation", false)
  || !navigationAllowed("home", true)
  || !/setSending\(false\)[\s\S]*setCancelling\(false\)/.test(files.stardust)
) {
  violations.push("Stardust navigation policy must unlock after the matching terminal settlement clears busy state");
}

if (/getDialogueHistory|normalizeHistory|日常回忆|view === "history"/.test(files.platform + files.registry)
  || !/data-stardust-area-card/.test(files.platform) || !/魔女工坊/.test(files.registry) || !/时空乱流/.test(files.registry)
  || /aria-label="Stardust 工作区"/.test(files.platform) || /data-stardust-tool-menu|Stardust 分区/.test(files.platform)
  || !/\{area === "workshop" && <StardustRail /.test(files.platform) || !/data-stardust-rail=\{area\}/.test(files.rail)) {
  violations.push("Stardust must own centered two-area cards and a registry-driven tool rail inside 魔女工坊, without reading or exposing Lumos daily history");
}
if (!/id: "chat"[^\n]*view: chatView, \.\.\.kept/.test(files.registry) || !/id: "translation"[^\n]*view: translationView, \.\.\.kept/.test(files.registry)
  || !/const kept = \{ keepAlive: true, lockNavigationWhileBusy: false \}/.test(files.registry)
  || !/keptAliveViews\.has\(key\) && visited\.has\(key\)/.test(files.platform)
  || !/<Chat purpose="chat" onBusyChange=\{onBusyChange\} \/>/.test(files.registry) || !/<Chat purpose="translation" onBusyChange=\{onBusyChange\} \/>/.test(files.registry)) {
  violations.push("ordinary chat/translation controllers and pending write guards must survive navigation between product areas");
}
if (!/appWindow\.minimize\(\)/.test(files.windowControls) || !/appWindow\.toggleMaximize\(\)/.test(files.windowControls)
  || !/appWindow\.isMaximized\(\)/.test(files.windowControls) || !/appWindow\.onResized/.test(files.windowControls)
  || !/data-window-control-error/.test(files.windowControls) || !/closeDisabled \|\| busy/.test(files.windowControls)
  || !/closeNavigation="close"/.test(files.platform)) {
  violations.push("reusable native window controls must observe maximize state, show failures, and preserve managed-window close guards");
}

const mobileSceneCopies = files.stardust.match(/<SceneDetails/g) ?? [];
if (
  !/<details[\s\S]{0,120}data-conversation-mobile-scene/.test(files.stardust)
  || !/data-conversation-mobile-scene[\s\S]{0,160}lg:hidden/.test(files.stardust)
  || mobileSceneCopies.length < 2
) {
  violations.push("scene state must remain accessible through a collapsible summary below the desktop lg breakpoint");
}
if (
  !/flex flex-col items-stretch gap-3 sm:flex-row sm:items-end/.test(files.stardust)
  || !/min-w-0 w-full flex-1 resize-none/.test(files.stardust)
  || !/h-\[58px\] w-full[^"]*sm:w-auto/.test(files.stardust)
) {
  violations.push("the Stardust composer must stack cleanly on narrow viewports without textarea or button overflow");
}
if (
  !/data-conversation-channel="traveler-input"/.test(files.stardust)
  || !/旅行者输入/.test(files.stardust)
  || !/whitespace-pre-wrap break-words/.test(files.stardust)
  || (files.stardust.match(/<TravelerInputCard/g) ?? []).length !== 2
) {
  violations.push("user submissions must render as whitespace-preserving neutral traveler-input cards, not character speech bubbles");
}

if (
  !/parseCompanionBeatEvent\(event\)/.test(files.objectRuntime)
  || !/zhText:\s*beat\.spokenZh/.test(files.objectRuntime)
  || /parseConversationBeatEvent\(event\)/.test(files.objectRuntime)
  || /zhText:[^\n]*(?:narrationZh|transcript|speechZh)/.test(files.objectRuntime)
) {
  violations.push("main companion bubble must consume the Companion spoken channel only, never Stardust narration or speech");
}
if (
  !/payload\.event !== "companion_beat"/.test(files.companionBeatEvents)
  || !/payload\.surface_mode !== "companion"/.test(files.companionBeatEvents)
  || !/outerSessionId !== sessionId/.test(files.companionBeatEvents)
  || !/correlationId !== turnId/.test(files.companionBeatEvents)
  || !/if \(!parsed\)/.test(files.objectRuntime)
  || !/return \{ operationId, role, phase: "ignored" \}/.test(files.objectRuntime)
) {
  violations.push("main bubble must fail closed for malformed, unscoped, cross-session, or Stardust-surface beats");
}

for (const channel of ["narration", "speech", "performance"]) {
  if (!files.stardust.includes(`data-conversation-channel="${channel}"`)) {
    violations.push(`dedicated Stardust timeline must render the ${channel} channel separately`);
  }
}
if (
  !/startDialogueTextTracked/.test(files.stardust)
  || !/conversation:\s*\{/.test(files.stardust)
  || !/matchStardustBeatEvent/.test(files.stardust)
) {
  violations.push("dedicated Stardust input and live beats must remain pinned to the stardust route");
}
if (
  !/TURN_TERMINAL_TIMEOUT_MS\s*=\s*90_000/.test(files.stardust)
  || !/handle\.completion\.catch/.test(files.stardust)
  || /handle\.completion\.then[\s\S]{0,200}settleTurn/.test(files.stardust)
) {
  violations.push("Stardust dispatch acceptance must not settle a turn; terminal events or the watchdog do that");
}
const watchdogStart = files.stardust.indexOf("terminalWatchdogRef.current = window.setTimeout");
const watchdogEnd = files.stardust.indexOf("}, TURN_TERMINAL_TIMEOUT_MS)", watchdogStart);
const watchdogSource = watchdogStart >= 0
  ? files.stardust.slice(watchdogStart, watchdogEnd >= 0 ? watchdogEnd : undefined)
  : "";
if (
  !/commandBus\.interruptConversation/.test(watchdogSource)
  || !/kind:\s*"turn_timeout"/.test(watchdogSource)
  || !/turn_id:\s*handle\.correlationId/.test(watchdogSource)
  || !/setCancelling\(true\)/.test(watchdogSource)
  || /settleTurn/.test(watchdogSource)
) {
  violations.push("Stardust watchdog must request targeted zero-impact cancellation and await the real terminal event");
}
if (!/const conversationView = view\("conversation", \(\) => import\("\.\.\/StardustConversation"\)/.test(files.registry)) {
  violations.push("Stardust Memories must own a dedicated Stardust child view");
}

for (const motion of ["tilt_head", "look_away", "cover_blush", "shake_head"]) {
  if (!new RegExp(`${motion}:\\s*"[^"]+"`).test(files.motionLabels)) {
    violations.push(`motion ${motion} must have a localized UI label`);
  }
}
if (!/\?\? "动作变化"/.test(files.motionLabels) || !/localizedMotionLabel/.test(files.speechBubble)) {
  violations.push("unknown motion IDs must use the shared safe localized fallback");
}
if (/replace\(\/\[_-\]\//.test(files.speechBubble)) {
  violations.push("SpeechBubble must never expose a raw motion ID fallback");
}

const platformWindowStart = files.app.indexOf("function PlatformWindow");
const platformWindowEnd = files.app.indexOf("function App", platformWindowStart + 1);
const platformWindow = platformWindowStart >= 0
  ? files.app.slice(platformWindowStart, platformWindowEnd >= 0 ? platformWindowEnd : undefined)
  : "";
if (!platformWindow || /addEventListener\(\s*"keydown"/.test(platformWindow)) {
  violations.push("PlatformWindow must not duplicate DialoguePlatform's Escape listener");
}

// Workbench controls come from the primitives in src/UI/ui/ (Select, Checkbox,
// Switch, Button, Input, Textarea). 时空乱流 views are paused work and keep
// their native controls; every other Stardust view file is checked.
const pausedViews = new Set(["StardustConversation.tsx", "StardustActivitiesWorkspace.tsx", "StardustActivityPanel.tsx"]);
const workbenchViews = [
  "DialoguePlatform.tsx",
  ...readdirSync(join(webRoot, "src", "UI")).filter((name) => /^Stardust.*\.tsx$/.test(name) && !pausedViews.has(name)),
  ...readdirSync(join(webRoot, "src", "UI", "stardust")).filter((name) => name.endsWith(".tsx")).map((name) => `stardust/${name}`),
];
// Opening JSX tags matched by `start`, read past `=>` inside attribute braces.
const openingTags = (source, start) => {
  const tags = [];
  for (const match of source.matchAll(start)) {
    let depth = 0, end = match.index;
    while (end < source.length && !(depth === 0 && source[end] === ">")) {
      if (source[end] === "{") depth += 1;
      else if (source[end] === "}") depth -= 1;
      end += 1;
    }
    tags.push(source.slice(match.index, end + 1));
  }
  return tags;
};
for (const name of workbenchViews) {
  const source = src("UI", ...name.split("/"));
  if (/<select\b/.test(source) || /type="(?:checkbox|range)"/.test(source)) {
    violations.push(`${name} must use the Select, Checkbox or Switch primitive, not a native select, checkbox or range input`);
  }
  if (/\bStardustSelect\b/.test(source)) {
    violations.push(`${name} must not use the removed StardustSelect`);
  }
  if (openingTags(source, /<input\b/g).some((tag) => !/\btype="file"/.test(tag)) || openingTags(source, /<textarea\b/g).length > 0) {
    violations.push(`${name} must use the Input or Textarea primitive for text fields`);
  }
  if (/^(?:export )?const \w+ = ["`][^"`\n]*\b(?:rounded|border|px-\d)/m.test(source)) {
    violations.push(`${name} must style controls through the primitives, not a per-view class constant`);
  }
}

if (violations.length > 0) {
  console.error("Stardust presentation/routing check failed:");
  for (const violation of violations) console.error(`- ${violation}`);
  process.exit(1);
}

console.log("Stardust presentation/routing check passed.");
