import { readFileSync } from "node:fs";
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
  roleplay: src("UI", "RoleplayConversation.tsx"),
  roleplaySettings: src("UI", "RoleplayChapterSettings.tsx"),
  roleplayAudio: src("Service", "roleplayAudioEvents.ts"),
  stardustAudioBridge: src("Service", "useStardustAudioBridge.ts"),
  rpBeatEvents: src("Service", "rpBeatEvents.ts"),
  roleplaySession: src("Service", "roleplaySession.ts"),
  settings: src("UI", "Settings", "SettingsTabCompanion.tsx"),
  speechBubble: src("UI", "SpeechBubble.tsx"),
  tts: src("Service", "tts.ts"),
  voice: src("Service", "useCompanionVoice.ts"),
  windowShell: src("Service", "useWindowShell.ts"),
};

const violations = [];

// Backend prompt ownership is part of the same product boundary as the UI.
const coreDialogue = (...parts) => readFileSync(
  join(webRoot, "..", "crates", "core", "src", "service", "dialogue", ...parts),
  "utf8",
);
const productionPromptSource = (name) => coreDialogue(name).split("#[cfg(test)]\nmod tests")[0];
const lumosBuilder = productionPromptSource("prompt_builder.rs");
const lumosContract = productionPromptSource("prompt_contract.rs");
const rpBuilder = productionPromptSource("rp_prompt_builder.rs");
const rpContract = productionPromptSource("rp_prompt_contract.rs");
const dialogueService = coreDialogue("service.rs");
if (
  /RpPreparedContext|config\.roleplay|build_dialogue_prompt_with_rp|for_roleplay|ROLEPLAY_NO_TOOLS_CONTRACT/.test(lumosBuilder + lumosContract)
  || !lumosContract.includes("Lumos 日常交谈 Spoken Beat 输出协议")
  || !lumosBuilder.includes('"character_knowledge": lore_entries')
  || /"world_book":/.test(lumosBuilder)
) {
  violations.push("Lumos prompt construction must own only daily state/memory and its own response contract");
}
if (
  /MemoryContext|CompanionStateSnapshot|render_dynamic_state|offline_travel_bridge|with_handbook_reference|discovery_prompt_cue/.test(rpBuilder)
  || !rpBuilder.includes("RoleplayPromptContract::new")
  || !rpBuilder.includes("context.trusted_director_instruction()")
  || !rpContract.includes("ROLEPLAY_NO_TOOLS_CONTRACT")
  || /REQUEST_INTERPRETATION_POLICY|LumosPromptContract/.test(rpContract)
  || !dialogueService.includes("rp_prompt_builder::build_roleplay_prompt")
  || !/if is_roleplay_surface \{\s*self\.effective_persona_prompt\(\)/.test(dialogueService)
) {
  violations.push("Stardust RP must use its dedicated chapter constructor/contract without Lumos state or discovery guidance");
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
  violations.push("RP timeout cancellation must use the dedicated zero-impact turn_timeout wire kind");
}

const removedClassificationPattern = /RpInputMode|inputMode|角色内|场外|导演/;
for (const name of ["chatPanel", "controller", "settings"]) {
  if (removedClassificationPattern.test(files[name])) {
    violations.push(`${name} still exposes a removed per-turn RP classification`);
  }
}

if (!/onSend:\s*\(\)\s*=>\s*void/.test(files.chatPanel)) {
  violations.push("main chat send callback must be parameterless and companion-owned");
}
if (!/dialogueSessionId:\s*string/.test(files.controller) || /\brp\s*:/.test(files.controller)) {
  violations.push("main companion controller must use its dialogue session without constructing RP context");
}
if (
  !/Dialogue dispatch requires a canonical explicit sessionId/.test(files.commandBus)
  || !/sessionId:\s*runtimeConfig\.companion\.session_id/.test(files.interactions)
  || /commandBus\.sendDialogueText/.test(files.mascotCanvas)
) {
  violations.push("every companion dialogue source must carry the configured canonical session instead of using an implicit default");
}
if (/defaultMode|voiceNarration/.test(files.tts + files.settings)) {
  violations.push("removed default-mode or narration-voice configuration remains in Web types/settings");
}
if (
  !/expansionBias/.test(files.settings)
  || !/语义判断/.test(files.settings)
  || /runtimeConfig\.roleplay|RpConfig|篇章设置/.test(files.settings)
) {
  violations.push("Lumos daily dialogue must own semantic Companion depth without RP policy state");
}
if (
  !/config\.roleplay/.test(files.roleplaySettings)
  || !/篇章设置/.test(files.roleplaySettings)
  || !/voiceEnabled/.test(files.roleplaySettings)
  || !/只影响演绎篇章/.test(files.roleplaySettings)
  || !/RoleplayChapterSettings/.test(files.roleplay)
) {
  violations.push("dedicated RP chapter settings must own RP pacing and voice state independently");
}
const roleplayAudioHandler = files.stardustAudioBridge;
if (
  /handleRoleplayAudioEvent|RoleplayPlaybackTracker|roleplaySurface|takeRoleplayAudioSegment/.test(files.eventBridge)
  || !/payload\.surface_mode === "roleplay"/.test(files.eventBridge)
  || !/useStardustAudioBridge\(\{/.test(files.app)
  || !/listenObjectEvents\(\(event\) =>/.test(files.stardustAudioBridge)
) {
  violations.push("Lumos must reject RP events; Stardust must own the separately wired RP audio bridge");
}
if (
  /voicePreference|readVoiceEnabledPreference|subscribeVoiceEnabledPreference/.test(files.roleplay)
  || !/config\.roleplay\.voiceEnabled/.test(files.roleplay)
  || /voiceEnabledRef/.test(roleplayAudioHandler)
) {
  violations.push("RP speech enablement must be independent from the desktop Companion voice preference");
}
if (
  !/payload\.event !== "companion_beat"/.test(files.companionBeatEvents)
  || !/elaina\.companion-beat\.v1/.test(files.companionBeatEvents)
  || !/mode !== "roleplay"/.test(files.rpBeatEvents)
) {
  violations.push("Companion and RP object-event decoders must reject each other's wire schemas");
}

if (!/DEFAULT_ROLEPLAY_SESSION_ID\s*=\s*"roleplay\.default"/.test(files.roleplaySession)) {
  violations.push("dedicated RP surface must use the explicit roleplay.default session boundary");
}
if (
  !/activeBranchId/.test(files.roleplaySession)
  || !/selectedAlternativeIds/.test(files.roleplaySession)
  || /candidate\.selected/.test(files.roleplaySession)
) {
  violations.push("RP restoration must project the active branch's selectedAlternativeIds only");
}

if (
  !/nonEmptyString\(rawBeat\.sessionId\)/.test(files.rpBeatEvents)
  || !/nonEmptyString\(rawBeat\.turnId\)/.test(files.rpBeatEvents)
  || !/const mode = rawBeat\.mode/.test(files.rpBeatEvents)
  || /payload\.(?:sessionId|turnId|mode)/.test(files.rpBeatEvents)
) {
  violations.push("RP beat route must be mandatory on the beat; transitional payload fallbacks are forbidden");
}
if (
  !/parsed\.route\.mode !== "roleplay"/.test(files.rpBeatEvents)
  || !/event\.correlation_id !== expected\.turnId/.test(files.rpBeatEvents)
  || !/parsed\.route\.sessionId !== expected\.sessionId/.test(files.rpBeatEvents)
  || !/parsed\.route\.turnId !== expected\.turnId/.test(files.rpBeatEvents)
) {
  violations.push("RP live-beat matching must validate correlation, session, turn, and surface mode");
}
if (!/export \{ matchRoleplayBeatEvent, parseRpBeatEvent \} from "\.\/rpBeatEvents"/.test(files.eventBus)) {
  violations.push("eventBus must expose the strict shared RP beat decoder to UI listeners");
}
if (
  !/export const listenObjectEvents/.test(files.eventBus)
  || !/const unObject = await listenObjectEvents/.test(files.eventBus)
  || !/listenObjectEvents\(\(event\) =>/.test(files.roleplay)
  || /safeListen<ObjectEventEnvelope>/.test(files.roleplay)
) {
  violations.push("companion and RP surfaces must share JSON-safe validated object-event decoding");
}
if (
  !/const \[listenerReady, setListenerReady\] = useState\(false\)/.test(files.roleplay)
  || !/listenerReadyRef\.current = true/.test(files.roleplay)
  || !/listenerReadyRef\.current = false/.test(files.roleplay)
  || !/!listenerReadyRef\.current/.test(files.roleplay)
  || !/disabled=\{sending \|\| !listenerReady/.test(files.roleplay)
) {
  violations.push("RP input must remain disabled until the object-event listener is registered and reset readiness on cleanup");
}

if (
  !/onBusyChange\?: \(busy: boolean\) => void/.test(files.roleplay)
  || !/const busy = sending \|\| cancelling/.test(files.roleplay)
  || !/onBusyChange\?\.\(busy\)/.test(files.roleplay)
  || !/onBusyChange\?\.\(false\)/.test(files.roleplay)
  || !/onBusyChange=\{handleRoleplayBusyChange\}/.test(files.platform)
) {
  violations.push("the RP child must report active/cancelling state to its platform owner and clear it on unmount");
}

const roleplayAudioMatcherSource = files.roleplayAudio;
if (
  /useCompanionAudio|playWav\(/.test(files.roleplay)
  || !/event\.source !== "engine\.multimodal"/.test(roleplayAudioMatcherSource)
  || !/tts_segment_synthesized/.test(roleplayAudioMatcherSource)
  || !/payload\.surface_mode !== "roleplay"/.test(roleplayAudioMatcherSource)
  || !/payload\.session_id !== expected\.sessionId/.test(roleplayAudioMatcherSource)
  || !/payload\.turn_id !== expected\.turnId/.test(roleplayAudioMatcherSource)
  || !/payload\.speech_id !== expected\.speechId/.test(roleplayAudioMatcherSource)
  || !/event\.correlation_id !== expected\.speechId/.test(roleplayAudioMatcherSource)
  || !/Number\.isSafeInteger\(sequence\)/.test(roleplayAudioMatcherSource)
  || !/playedEventIds\.has\(eventId\)/.test(roleplayAudioMatcherSource)
  || !/playedEventIds\.add\(eventId\)/.test(roleplayAudioMatcherSource)
  || !/Number\.isSafeInteger\(pauseAfterMs\)/.test(roleplayAudioMatcherSource)
  || !/handleRoleplayAudioEvent/.test(files.stardustAudioBridge)
  || !/takeRoleplayAudioSegment/.test(files.stardustAudioBridge)
  || !/audio\.playWav\(queued\.wavPath/.test(files.stardustAudioBridge)
  || !/surface: "roleplay"/.test(files.stardustAudioBridge)
  || !/enqueueOrderedSpeechSegment/.test(files.stardustAudioBridge)
) {
  violations.push("RP speech must be routed, ordered, and deduplicated through the main window's single audio sink");
}
if (
  !/export interface RoleplayAudioSurfaceLease/.test(files.audioLease)
  || !/authorizeTurn: \(sessionId: string, turnId: string\) => boolean/.test(files.audioLease)
  || !/export const readRoleplayAudioGrant/.test(files.audioLease)
  || !/export const subscribeRoleplayAudioGrant/.test(files.audioLease)
  || !/lease\?\.token !== token/.test(files.audioLease)
  || !/parseAudioSurfaceLeaseValue\(value\) !== "roleplay"/.test(files.audioLease)
  || !/const isOwner = \(\) => \{[\s\S]*?readRawLease\(\)/.test(files.audioLease)
  || !/surface\?: AudioSurfaceOwner/.test(files.audioSink)
  || !/roleplayGrantToken\?: string/.test(files.audioSink)
  || !/readRoleplayAudioGrant\(\)/.test(files.audioSink)
  || !/ownsPlaybackEntry\(next\.callbacks\)/.test(files.audioSink)
  || !/scope: AudioPlaybackSurfaceScope = "companion"/.test(files.audioSink)
  || !/audioLeaseRef\.current\?\.isOwner\(\) !== true/.test(files.roleplay)
  || !/lease\.subscribe\(\(owned\)/.test(files.roleplay)
  || !/audioLease\?\.authorizeTurn\(sessionId, turnId\)/.test(files.roleplay)
  || !/startDialogueTextTracked\([\s\S]*?\(turnId\) =>/.test(files.roleplay)
  || !/readAudioSurfaceOwner\(\) !== "companion"/.test(files.voice)
  || !/readRoleplayAudioGrant\(\)/.test(files.stardustAudioBridge)
  || !/grant\?\.sessionId !== sessionId/.test(files.stardustAudioBridge)
  || !/roleplayGrantToken: active\.grantToken/.test(files.stardustAudioBridge)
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
  || !/roleplaySurfaceResolved: platformWindowResolved/.test(files.app)
  || !/roleplaySurfaceResolvedRef/.test(files.stardustAudioBridge)
  || !/roleplaySurfaceResolvedRef\.current && !roleplaySurfaceOpenRef\.current/.test(files.stardustAudioBridge)
) {
  violations.push("a main-Webview reload must reconcile the already-open RP window before accepting or cancelling routed audio");
}

const takeAudioFixture = (event, expected, playedEventIds) => {
  const payload = event.payload ?? {};
  const eventName = typeof payload.event === "string" ? payload.event : "";
  if (event.source !== "engine.multimodal" || event.status !== "delta") return null;
  if (eventName !== "tts_segment_synthesized") return null;
  if (
    payload.surface_mode !== "roleplay"
    || payload.session_id !== expected.sessionId
    || payload.turn_id !== expected.turnId
    || payload.speech_id !== expected.speechId
    || event.correlation_id !== expected.speechId
  ) return null;
  if (!payload.wav_path || !Number.isSafeInteger(payload.sequence) || payload.sequence < 1 || playedEventIds.has(event.id)) return null;
  playedEventIds.add(event.id);
  return { wavPath: payload.wav_path, sequence: payload.sequence };
};
const rpAudioFixture = {
  id: "audio-rp-1",
  source: "engine.multimodal",
  status: "delta",
  correlation_id: "speech-rp-1",
  payload: {
    event: "tts_segment_synthesized",
    surface_mode: "roleplay",
    session_id: "roleplay.default",
    turn_id: "turn-rp-1",
    speech_id: "speech-rp-1",
    sequence: 1,
    pause_after_ms: 180,
    wav_path: "rp-segment.wav",
  },
};
const rpAudioSeen = new Set();
const expectedRpAudioRoute = {
  sessionId: "roleplay.default",
  turnId: "turn-rp-1",
  speechId: "speech-rp-1",
};
const mismatchedAudioFixtures = [
  { ...rpAudioFixture, source: "engine.dialogue" },
  { ...rpAudioFixture, payload: { ...rpAudioFixture.payload, surface_mode: "companion" } },
  { ...rpAudioFixture, payload: { ...rpAudioFixture.payload, session_id: "other" } },
  { ...rpAudioFixture, payload: { ...rpAudioFixture.payload, turn_id: "other" } },
  { ...rpAudioFixture, payload: { ...rpAudioFixture.payload, speech_id: "speech-other" } },
  { ...rpAudioFixture, correlation_id: "speech-other" },
  { ...rpAudioFixture, payload: { ...rpAudioFixture.payload, sequence: 0 } },
];
if (
  mismatchedAudioFixtures.some((event) => takeAudioFixture(event, expectedRpAudioRoute, rpAudioSeen) !== null)
  || takeAudioFixture(rpAudioFixture, expectedRpAudioRoute, rpAudioSeen)?.wavPath !== "rp-segment.wav"
  || takeAudioFixture(rpAudioFixture, expectedRpAudioRoute, rpAudioSeen) !== null
) {
  violations.push("RP speech route policy must reject every mismatched surface/session/turn/speech/sequence and accept one matching event once");
}

if (
  !/event\.payload\?\.surface_mode === "roleplay"/.test(files.roleplay)
  || !/event\.payload\?\.session_id === sessionId/.test(files.roleplay)
  || !/commandBus\.cancelSpeech\(activeSpeech\.speechId, activeSpeech\.turnId\)/.test(files.roleplay)
  || !/speechTerminalStatus === "failed" \|\| speechTerminalStatus === "cancelled"/.test(files.roleplay)
) {
  violations.push("RP terminal settlement and cancellation must share the roleplay surface/session route without creating a second audio sink");
}

const escapeHandlerStart = files.platform.indexOf("const handleKeyDown = (event: KeyboardEvent)");
const escapeHandlerEnd = files.platform.indexOf("window.addEventListener", escapeHandlerStart);
const escapeHandlerSource = escapeHandlerStart >= 0
  ? files.platform.slice(escapeHandlerStart, escapeHandlerEnd >= 0 ? escapeHandlerEnd : undefined)
  : "";
const lockedNavigationButtons = files.platform.match(/disabled=\{roleplayNavigationLocked\}/g) ?? [];
if (
  !/const \[roleplayBusy, setRoleplayBusy\] = useState\(false\)/.test(files.platform)
  || !/const roleplayNavigationLocked = view === "roleplay" && roleplayBusy/.test(files.platform)
  || !/if \(roleplayNavigationLocked\)[\s\S]*event\.preventDefault\(\)[\s\S]*return/.test(escapeHandlerSource)
  || !/if \(roleplayNavigationLocked\) return/.test(files.platform)
  || lockedNavigationButtons.length !== 2
) {
  violations.push("an active RP turn must block back, close, and Escape navigation so the listener cannot unmount mid-turn");
}

const nativeCloseGuardStart = files.platform.indexOf("getCurrentWebviewWindow().onCloseRequested");
const nativeCloseGuardEnd = files.platform.indexOf("}).then", nativeCloseGuardStart);
const nativeCloseGuardSource = nativeCloseGuardStart >= 0
  ? files.platform.slice(nativeCloseGuardStart, nativeCloseGuardEnd >= 0 ? nativeCloseGuardEnd : undefined)
  : "";
if (
  !/const roleplayBusyRef = useRef\(false\)/.test(files.platform)
  || !/roleplayBusyRef\.current = busy/.test(files.platform)
  || !/if \(!roleplayBusyRef\.current\) return/.test(nativeCloseGuardSource)
  || !/event\.preventDefault\(\)/.test(nativeCloseGuardSource)
) {
  violations.push("the native WebView close request must be prevented only while an RP turn is busy");
}

const navigationAllowed = (view, busy) => !(view === "roleplay" && busy);
if (
  navigationAllowed("roleplay", true)
  || !navigationAllowed("roleplay", false)
  || !navigationAllowed("memories", true)
  || !/setSending\(false\)[\s\S]*setCancelling\(false\)/.test(files.roleplay)
) {
  violations.push("RP navigation policy must unlock after the matching terminal settlement clears busy state");
}

const mobileSceneCopies = files.roleplay.match(/<SceneDetails/g) ?? [];
if (
  !/<details[\s\S]{0,120}data-rp-mobile-scene/.test(files.roleplay)
  || !/data-rp-mobile-scene[\s\S]{0,160}lg:hidden/.test(files.roleplay)
  || mobileSceneCopies.length < 2
) {
  violations.push("scene state must remain accessible through a collapsible summary below the desktop lg breakpoint");
}
if (
  !/flex flex-col items-stretch gap-3 sm:flex-row sm:items-end/.test(files.roleplay)
  || !/min-w-0 w-full flex-1 resize-none/.test(files.roleplay)
  || !/h-\[58px\] w-full[^"]*sm:w-auto/.test(files.roleplay)
) {
  violations.push("the RP composer must stack cleanly on narrow viewports without textarea or button overflow");
}
if (
  !/data-rp-channel="traveler-input"/.test(files.roleplay)
  || !/旅行者输入/.test(files.roleplay)
  || !/whitespace-pre-wrap break-words/.test(files.roleplay)
  || (files.roleplay.match(/<TravelerInputCard/g) ?? []).length !== 2
) {
  violations.push("user submissions must render as whitespace-preserving neutral traveler-input cards, not character speech bubbles");
}

if (
  !/parseCompanionBeatEvent\(event\)/.test(files.objectRuntime)
  || !/zhText:\s*beat\.spokenZh/.test(files.objectRuntime)
  || /parseRpBeatEvent\(event\)/.test(files.objectRuntime)
  || /zhText:[^\n]*(?:narrationZh|transcript|speechZh)/.test(files.objectRuntime)
) {
  violations.push("main companion bubble must consume the Companion spoken channel only, never RP narration or speech");
}
if (
  !/payload\.event !== "companion_beat"/.test(files.companionBeatEvents)
  || !/payload\.surface_mode !== "companion"/.test(files.companionBeatEvents)
  || !/outerSessionId !== sessionId/.test(files.companionBeatEvents)
  || !/correlationId !== turnId/.test(files.companionBeatEvents)
  || !/if \(!parsed\)/.test(files.objectRuntime)
  || !/return \{ operationId, role, phase: "ignored" \}/.test(files.objectRuntime)
) {
  violations.push("main bubble must fail closed for malformed, unscoped, cross-session, or RP-surface beats");
}

for (const channel of ["narration", "speech", "performance"]) {
  if (!files.roleplay.includes(`data-rp-channel="${channel}"`)) {
    violations.push(`dedicated RP timeline must render the ${channel} channel separately`);
  }
}
if (
  !/startDialogueTextTracked/.test(files.roleplay)
  || !/mode:\s*"roleplay"/.test(files.roleplay)
  || !/matchRoleplayBeatEvent/.test(files.roleplay)
) {
  violations.push("dedicated RP input and live beats must remain pinned to the roleplay route");
}
if (
  !/TURN_TERMINAL_TIMEOUT_MS\s*=\s*90_000/.test(files.roleplay)
  || !/handle\.completion\.catch/.test(files.roleplay)
  || /handle\.completion\.then[\s\S]{0,200}settleTurn/.test(files.roleplay)
) {
  violations.push("RP dispatch acceptance must not settle a turn; terminal events or the watchdog do that");
}
const watchdogStart = files.roleplay.indexOf("terminalWatchdogRef.current = window.setTimeout");
const watchdogEnd = files.roleplay.indexOf("}, TURN_TERMINAL_TIMEOUT_MS)", watchdogStart);
const watchdogSource = watchdogStart >= 0
  ? files.roleplay.slice(watchdogStart, watchdogEnd >= 0 ? watchdogEnd : undefined)
  : "";
if (
  !/commandBus\.interruptDialogue/.test(watchdogSource)
  || !/kind:\s*"turn_timeout"/.test(watchdogSource)
  || !/turn_id:\s*handle\.correlationId/.test(watchdogSource)
  || !/setCancelling\(true\)/.test(watchdogSource)
  || /settleTurn/.test(watchdogSource)
) {
  violations.push("RP watchdog must request targeted zero-impact cancellation and await the real terminal event");
}
if (!/view === "roleplay"/.test(files.platform) || !/RoleplayConversation/.test(files.platform)) {
  violations.push("Stardust Memories must own a dedicated RP child view");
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

if (violations.length > 0) {
  console.error("RP presentation/routing check failed:");
  for (const violation of violations) console.error(`- ${violation}`);
  process.exit(1);
}

console.log("RP presentation/routing check passed.");
