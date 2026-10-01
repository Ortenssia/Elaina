import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const root = fileURLToPath(new URL("..", import.meta.url));
const require = createRequire(import.meta.url);
const noop = () => {};

// Execute the production hooks with controlled event order and time.
function loader(overrides = {}) {
  const cache = new Map();
  function load(path) {
    path = resolve(path);
    if (!existsSync(path)) path += existsSync(`${path}.ts`) ? ".ts" : ".tsx";
    if (cache.has(path)) return cache.get(path).exports;
    const module = { exports: {} };
    cache.set(path, module);
    const output = ts.transpileModule(readFileSync(path, "utf8"), {
      fileName: path,
      compilerOptions: {
        module: ts.ModuleKind.CommonJS,
        target: ts.ScriptTarget.ES2020,
        jsx: ts.JsxEmit.ReactJSX,
        esModuleInterop: true,
      },
    }).outputText;
    new Function("require", "module", "exports", output)((id) => {
      if (id in overrides) return overrides[id];
      return id.startsWith(".") ? load(resolve(dirname(path), id)) : require(id);
    }, module, module.exports);
    return module.exports;
  }
  return (path) => load(resolve(root, path));
}

function hookHarness() {
  let cursor = 0;
  const slots = [];
  let effects = [];
  const api = {
    useState(initial) {
      const index = cursor++;
      if (!(index in slots)) slots[index] = typeof initial === "function" ? initial() : initial;
      return [slots[index], (next) => { slots[index] = typeof next === "function" ? next(slots[index]) : next; }];
    },
    useReducer(reducer, initial) {
      const [value, setValue] = api.useState(initial);
      return [value, (event) => setValue((previous) => reducer(previous, event))];
    },
    useRef(initial) {
      const index = cursor++;
      return slots[index] ??= { current: initial };
    },
    useEffect(fn, deps) {
      const index = cursor++;
      const previous = slots[index];
      if (!previous || deps.some((dep, i) => !Object.is(dep, previous.deps[i]))) {
        previous?.cleanup?.();
        slots[index] = { deps };
        effects.push(() => { slots[index].cleanup = fn(); });
      }
    },
    useCallback(fn, deps) { return api.useMemo(() => fn, deps); },
    useMemo(fn, deps) {
      const index = cursor++;
      const previous = slots[index];
      if (!previous || deps.some((dep, i) => !Object.is(dep, previous.deps[i]))) slots[index] = { deps, value: fn() };
      return slots[index].value;
    },
  };
  return {
    api,
    render(fn) {
      cursor = 0;
      const result = fn();
      const pending = effects;
      effects = [];
      pending.forEach((effect) => effect());
      return result;
    },
    unmount() {
      slots.forEach((slot) => slot?.cleanup?.());
    },
  };
}

function fakeClock() {
  let now = 0;
  let nextId = 0;
  const timers = new Map();
  return {
    now: () => now,
    setTimeout(fn, ms) {
      const id = ++nextId;
      timers.set(id, { fn, due: now + ms });
      return id;
    },
    clearTimeout(id) { timers.delete(id); },
    advance(ms) {
      now += ms;
      for (const [id, timer] of [...timers]) {
        if (timer.due <= now && timers.has(id)) {
          timers.delete(id);
          timer.fn();
        }
      }
    },
  };
}

function companionScenario(waitingSpeech) {
  const clock = fakeClock();
  globalThis.window = clock;
  globalThis.clearTimeout = clock.clearTimeout;
  const harness = hookHarness();
  let listener;
  let status = "ready";
  let speechRequests = 0;
  let serial = 0;
  const notices = [];
  const playback = [];
  const load = loader({
    react: harness.api,
    "./eventBus": { wireCompanionEventBus: async (events) => { listener = events; return noop; } },
    "./commandBus": { commandBus: { cancelSpeech: async () => {}, interruptDialogue: async () => {} } },
    "./audioSurfaceLease": {
      readAudioSurfaceOwner: () => "companion",
      readStardustAudioGrant: () => null,
      subscribeAudioSurfaceOwner: () => noop,
      subscribeStardustAudioGrant: () => noop,
    },
  });
  const bubbles = new Proxy({}, { get: () => noop });
  const audio = {
    claimExpectedSpeech: () => null,
    currentPlaybackIntent: () => 1,
    isPlaybackIntentCurrent: () => true,
    stopAudio: () => 1,
    transitionSpeechPlayback: noop,
    playWav(_path, callbacks) { playback.push(callbacks); },
  };
  const setStatusText = (value) => { status = value; };
  const { useCompanionDialogueStream } = load("src/Service/useCompanionDialogueStream.ts");
  const { useCompanionEventBridge } = load("src/Service/useCompanionEventBridge.ts");
  const appSource = readFileSync(resolve(root, "src/App.tsx"), "utf8");
  const start = appSource.indexOf("  const finishDialogueTurn =");
  const end = appSource.indexOf("  const companionChat =", start);
  assert(start >= 0 && end > start, "App dialogue completion source must be found");
  const appFunctions = ts.transpileModule(
    `${appSource.slice(start, end)}\nexport { finishDialogueTurn, scheduleDialogueIdleFinish };`,
    { fileName: "App.tsx", compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020 } },
  ).outputText;
  let stream;
  harness.render(() => {
    stream = useCompanionDialogueStream({
      bubbles,
      interactionLanguage: "zh",
      setSubmissionLocked: noop,
      setStatusText,
      ttsSpeechLanguage: "ja",
      voiceEnabled: true,
      responseDisplayMode: "instant",
      displayPrimaryLanguage: "zh",
      displaySubtitleEnabled: false,
      displaySubtitleLanguage: "ja",
      emotionDecorationStyle: "natural",
    });
    const exports = {};
    new Function("dialogueStream", "runtimeConfig", "voiceEnabled", "speechBubbles", "companionVoice", "exports", appFunctions)(
      stream,
      { companion: { tts_speech_language: "ja" } },
      true,
      bubbles,
      { speakText: async () => { speechRequests += 1; return true; } },
      exports,
    );
    useCompanionEventBridge({
      waitingSpeech,
      sessionId: "default",
      audio,
      bubbles,
      dialogueStream: stream,
      finishDialogueTurn: exports.finishDialogueTurn,
      scheduleDialogueIdleFinish: exports.scheduleDialogueIdleFinish,
      setCharacterState: noop,
      setCurrentMood: noop,
      setSubmissionLocked: noop,
      setMascotMood: noop,
      setMascotMotionGroup: noop,
      setMediaBusy: noop,
      setStatusText,
      showSystemNotice: (notice) => notices.push(notice),
      statusText: "ready",
      reserveSubmissionLock: () => true,
      releaseSubmissionLock: noop,
      voiceEnabled: true,
    });
  });
  const emit = (speech, event, phase = "delta", extra = {}) => listener.onObjectEvent({
    id: `evt-${++serial}`,
    source: speech ? "engine.multimodal" : "engine.dialogue",
    kind: phase === "delta" ? "output_delta" : "capability_started",
    status: phase,
    correlation_id: speech ? "speech-original" : "turn-original",
    payload: {
      session_id: "default",
      surface_mode: "companion",
      ...(speech
        ? { capability_id: "capability.speech_synthesis", speech_id: "speech-original", turn_id: "turn-original", standalone: false }
        : { domain: "dialogue" }),
      event,
      ...extra,
    },
  });
  const begin = () => {
    emit(false, "", "started");
    emit(false, "zh_token", "delta", { text: "思考中..." });
    emit(false, "companion_beat", "delta", {
      beat: {
        schemaId: "elaina.companion-beat.v1",
        sessionId: "default",
        turnId: "turn-original",
        sequence: 1,
        spokenZh: "不用勉强自己。",
        speech: "我慢しなくていいのよ。",
        speechLanguage: "ja",
        emotion: "Normal",
        motion: "none",
        pauseAfterMs: 0,
        finalBeat: true,
      },
    });
  };
  const startSpeech = () => {
    emit(true, "", "started");
    emit(true, "tts_incremental_started");
  };
  const segment = (sequence) => emit(true, "tts_segment_synthesized", "delta", {
    wav_path: `segment-${sequence}.wav`, sequence,
  });
  const finish = () => emit(false, "stream_finished");
  return {
    begin, startSpeech, segment, finish, emit, clock, notices, playback,
    status: () => status,
    speechRequests: () => speechRequests,
    semantic(type, payload) { listener.onSemanticEvent({ event_type: type, payload }); },
    object(event) { listener.onObjectEvent(event); },
  };
}

// Stardust envelopes must not mutate Lumos playback, status, or synthesis state,
// even when a stale/misrouted envelope carries the current Lumos session ID.
let run = companionScenario();
run.begin();
const lumosStatus = run.status();
run.emit(true, "", "started", { surface_mode: "stardust" });
run.emit(true, "tts_segment_synthesized", "delta", {
  surface_mode: "stardust", owner: "stardust", subsystem: "conversation", wav_path: "conversation.wav", sequence: 1,
});
run.emit(false, "status_changed", "delta", {
  surface_mode: "stardust", owner: "stardust", subsystem: "conversation", status: "tts_fallback:primary->backup:ja",
});
assert.equal(run.playback.length, 0);
assert.equal(run.speechRequests(), 0);
assert.equal(run.status(), lumosStatus);
assert.deepEqual(run.notices, []);

function stardustScenario(initial = {}) {
  const harness = hookHarness();
  let owner = "stardust";
  let grant = {
    token: "conversation-grant", sessionId: "stardust.default", turnId: "conversation-turn",
    issuedAt: Date.now() + 1000,
  };
  const ownerListeners = new Set();
  const grantListeners = new Set();
  const played = [];
  const stopped = [];
  const cancelled = [];
  const notices = [];
  let listener;
  let registrations = 0;
  let unregistrations = 0;
  let serial = 0;
  const subscribe = (listeners) => (callback) => {
    listeners.add(callback);
    return () => listeners.delete(callback);
  };
  const load = loader({
    react: harness.api,
    "./eventBus": {
      listenObjectEvents: async (callback) => {
        listener = callback;
        registrations += 1;
        return () => { unregistrations += 1; };
      },
    },
    "./commandBus": {
      commandBus: { cancelSpeech: async (...route) => cancelled.push(route) },
    },
    "./audioSurfaceLease": {
      readAudioSurfaceOwner: () => owner,
      readStardustAudioGrant: () => grant,
      subscribeAudioSurfaceOwner: subscribe(ownerListeners),
      subscribeStardustAudioGrant: subscribe(grantListeners),
    },
  });
  const { useStardustAudioBridge } = load("src/Service/useStardustAudioBridge.ts");
  const audio = {
    playWav: (path, callbacks) => played.push({ path, callbacks }),
    stopAudio: (...args) => { stopped.push(args); return 1; },
  };
  let options = {
    audio, stardustSurfaceOpen: true, stardustSurfaceResolved: true,
    showSystemNotice: (notice) => notices.push(notice), ...initial,
  };
  const render = (patch = {}) => {
    options = { ...options, ...patch };
    harness.render(() => useStardustAudioBridge(options));
  };
  render();
  const event = (status, payload = {}, envelope = {}) => ({
    id: `conversation-event-${++serial}`, source: "engine.multimodal",
    kind: status === "delta" ? "output_delta" : "capability_started",
    status, correlation_id: "conversation-speech",
    payload: {
      surface_mode: "stardust", owner: "stardust", subsystem: "conversation", session_id: "stardust.default",
      turn_id: "conversation-turn", speech_id: "conversation-speech", standalone: false,
      capability_id: "capability.speech_synthesis", ...payload,
    }, ...envelope,
  });
  return {
    played, stopped, cancelled, notices, render, event,
    start: (payload = {}, envelope = {}) => listener(event("started", payload, envelope)),
    emit: (event) => listener(event),
    segment: (sequence, payload = {}, envelope = {}) => listener(event("delta", {
      event: "tts_segment_synthesized", sequence, wav_path: `conversation-${sequence}.wav`,
      pause_after_ms: 0, ...payload,
    }, envelope)),
    changeGrant(next) {
      grant = next;
      grantListeners.forEach((callback) => callback(grant));
    },
    changeOwner(next) {
      owner = next;
      ownerListeners.forEach((callback) => callback(owner));
    },
    registrations: () => registrations,
    unregistrations: () => unregistrations,
    unmount: harness.unmount,
  };
}

let conversation = stardustScenario();
conversation.start({ surface_mode: "companion" });
conversation.segment(1, { surface_mode: "companion" });
assert.equal(conversation.played.length, 0);
assert.equal(conversation.cancelled.length, 0, "Stardust must leave Lumos speech alone");
conversation.start();
conversation.segment(2);
assert.equal(conversation.played.length, 0, "out-of-order Stardust audio waits for the missing segment");
const first = conversation.event("delta", {
  event: "tts_segment_synthesized", sequence: 1,
  wav_path: "conversation-1.wav", pause_after_ms: 300,
});
conversation.emit(first);
conversation.emit(first);
assert.deepEqual(conversation.played.map((entry) => entry.path), ["conversation-1.wav", "conversation-2.wav"]);
assert.equal(conversation.played[0].callbacks.pauseAfterMs, 300);
assert.equal(conversation.played[0].callbacks.surface, "stardust");
assert.equal(conversation.played[0].callbacks.stardustGrantToken, "conversation-grant");
assert.equal(conversation.played[0].callbacks.sessionId, "stardust.default");
conversation.render();
assert.equal(conversation.registrations(), 1, "a shell render must not restart the Stardust listener");
conversation.segment(3, { session_id: "other-session" });
conversation.segment(3, { turn_id: "other-turn" });
conversation.segment(3, {}, { correlation_id: "other-speech" });
assert.equal(conversation.played.length, 2, "mismatched audio cannot enter the Stardust queue");
conversation.emit(conversation.event("failed", { turn_id: "other-turn" }));
assert.deepEqual(conversation.notices, []);
conversation.segment(3);
assert.equal(conversation.played.length, 3);
conversation.emit(conversation.event("finished"));
assert.equal(conversation.stopped.length, 1, "successful synthesis must let queued audio finish");
conversation.segment(4);
assert.equal(conversation.played.length, 3);
conversation.unmount();
await new Promise((resolve) => setImmediate(resolve));
assert.equal(conversation.unregistrations(), 1, "async listener registration must clean up after unmount");

conversation = stardustScenario();
conversation.start({ session_id: "other-session" });
assert.deepEqual(conversation.cancelled, [["conversation-speech", "conversation-turn"]]);
conversation.start({ standalone: true });
assert.equal(conversation.cancelled.length, 2);
conversation.changeGrant({ token: "old", sessionId: "stardust.default", turnId: "conversation-turn", issuedAt: 0 });
conversation.start();
assert.equal(conversation.cancelled.length, 3, "a new Stardust window cannot inherit an older turn grant");

for (const revoke of [
  (run) => run.changeGrant(null),
  (run) => run.changeOwner("companion"),
  (run) => run.render({ stardustSurfaceOpen: false }),
]) {
  conversation = stardustScenario();
  conversation.start();
  revoke(conversation);
  assert.deepEqual(conversation.cancelled, [["conversation-speech", "conversation-turn"]]);
  assert(conversation.stopped.every(([, surface]) => surface === "stardust"));
  conversation.segment(1);
  assert.equal(conversation.played.length, 0, "revoked Stardust audio must stay out of the queue");
}

conversation = stardustScenario({ stardustSurfaceOpen: false, stardustSurfaceResolved: false });
conversation.changeGrant({ token: "restored", sessionId: "stardust.default", turnId: "conversation-turn", issuedAt: 0 });
conversation.render({ stardustSurfaceOpen: true, stardustSurfaceResolved: true });
conversation.start();
conversation.segment(1);
assert.equal(conversation.played.length, 1, "a shell reload must preserve an already-open Stardust window's grant");
conversation.emit(conversation.event("failed"));
assert(conversation.notices[0].startsWith("星屑之忆："));
conversation.segment(2);
assert.equal(conversation.played.length, 1);

run = companionScenario();
run.begin();
run.startSpeech();
run.segment(1);
run.finish();
run.clock.advance(16000);
assert.equal(run.speechRequests(), 0, "speech-first must not resynthesize the completed turn");

run = companionScenario();
run.begin();
run.finish();
run.startSpeech();
run.segment(1);
run.clock.advance(16000);
assert.equal(run.speechRequests(), 0, "dialogue-first must not resynthesize the completed turn");
run.semantic("voice_text_ready", { turn_id: "turn-original", text: "我慢しなくていいのよ。" });
assert.equal(run.speechRequests(), 0, "a late voice outcome must not reopen streamed speech");

run = companionScenario();
run.begin();
run.clock.advance(8001);
assert.equal(run.speechRequests(), 0, "an idle beat may reveal text but not synthesize it");
run.startSpeech();
run.segment(1);
run.finish();
run.clock.advance(16000);
assert.equal(run.speechRequests(), 0, "late streamed speech still owns the turn");

run = companionScenario();
run.begin();
run.finish();
run.semantic("voice_text_ready", { turn_id: "turn-original", text: "我慢しなくていいのよ。" });
assert.equal(run.speechRequests(), 1, "legacy voice outcome still dispatches exactly once");

run = companionScenario();
run.begin();
run.finish();
run.clock.advance(15001);
assert.equal(run.speechRequests(), 0, "a missing voice outcome may finish the display but never synthesize a fallback");

run = companionScenario();
run.begin();
run.emit(true, "", "started");
run.emit(true, "tts_synthesized", "delta", { wav_path: "full.wav" });
assert.equal(run.status(), "synthesizing", "WAV arrival does not mean playback started");
run.playback[0].onStarted();
assert.equal(run.status(), "speaking");
run.playback[0].onBuffering();
assert.equal(run.status(), "synthesizing");
run.playback[0].onStarted();
assert.equal(run.status(), "speaking");
run.playback[0].onFailed(new Error("音频输出尚未就绪"));
assert.equal(run.status(), "ready");
assert(run.notices.some((notice) => notice.includes("语音播放失败")));

run = companionScenario();
run.begin();
run.startSpeech();
run.segment(1);
run.playback[0].onStarted();
assert.equal(run.status(), "speaking");
run.playback[0].onBuffering();
assert.equal(run.status(), "synthesizing");
run.playback[0].onStarted();
assert.equal(run.status(), "speaking");
run.playback[0].onCompleted();
assert.equal(run.status(), "synthesizing", "a gap between segments is not speech");
run.segment(2);
run.playback[1].onStarted();
assert.equal(run.status(), "speaking");
run.playback[1].onCompleted();
run.emit(true, "tts_incremental_committed");
assert.equal(run.status(), "ready");

run = companionScenario();
run.begin();
run.startSpeech();
run.segment(1);
run.segment(2);
run.playback[0].onFailed(new Error("音频输出尚未就绪"));
run.playback[1].onFailed(new Error("音频输出尚未就绪"));
run.emit(true, "tts_incremental_committed");
assert.equal(run.notices.filter((notice) => notice.includes("语音播放失败")).length, 1);
assert.equal(run.status(), "ready");

async function audioScenario(resume, gesture = false) {
  const clock = fakeClock();
  let started = false;
  let result;
  let playCalls = 0;
  let resumeCalls = 0;
  let bufferingCalls = 0;
  let context;
  let media;
  const listeners = new Map();
  const connection = { connect: noop, disconnect: noop };
  class AudioContextStub {
    state = "suspended";
    destination = {};
    constructor() { context = this; }
    resume() { resumeCalls += 1; return resume(this); }
    createMediaElementSource() { return connection; }
    createAnalyser() {
      return { ...connection, frequencyBinCount: 128, getByteTimeDomainData: (data) => data.fill(128) };
    }
    addEventListener(name, callback) { listeners.set(`context:${name}`, callback); }
    removeEventListener(name) { listeners.delete(`context:${name}`); }
  }
  class AudioStub {
    duration = 1;
    currentTime = 0;
    constructor() { media = this; }
    play() { playCalls += 1; this.onplaying?.(); return Promise.resolve(); }
    pause() {}
  }
  globalThis.window = {
    ...clock,
    AudioContext: AudioContextStub,
    addEventListener: (name, callback) => listeners.set(name, callback),
    removeEventListener: (name) => listeners.delete(name),
  };
  globalThis.Audio = AudioStub;
  globalThis.requestAnimationFrame = () => 1;
  globalThis.cancelAnimationFrame = noop;
  const load = loader({ "@tauri-apps/api/core": { convertFileSrc: (path) => path } });
  const { installAudioGestureUnlock, playAudioWithLipSync } = load("src/Service/audio.ts");
  if (gesture) {
    const uninstall = installAudioGestureUnlock();
    listeners.get("click")();
    await new Promise((resolve) => setImmediate(resolve));
    uninstall();
  }
  const handle = playAudioWithLipSync(
    "test.wav", noop, (outcome) => { result = outcome; },
    () => { started = true; }, undefined, () => { bufferingCalls += 1; },
  );
  await new Promise((resolve) => setImmediate(resolve));
  return {
    clock, handle, media, context, listeners,
    started: () => started, result: () => result,
    playCalls: () => playCalls, resumeCalls: () => resumeCalls,
    bufferingCalls: () => bufferingCalls,
  };
}

let audio = await audioScenario(async (context) => { context.state = "running"; }, true);
assert.equal(audio.started(), true);
assert.equal(audio.playCalls(), 1);
assert.equal(audio.resumeCalls(), 1, "the first gesture unlocks the context before delayed speech");
audio.handle.stop();

audio = await audioScenario(async (context) => { context.state = "running"; });
audio.media.onwaiting();
assert.equal(audio.bufferingCalls(), 1);
audio.clock.advance(15001);
assert.equal(audio.result()?.status, "failed", "a stalled playback must terminate");

audio = await audioScenario(async (context) => { context.state = "running"; });
audio.context.state = "suspended";
audio.listeners.get("context:statechange")();
assert.equal(audio.result()?.status, "failed", "output suspension after playback start must terminate");

audio = await audioScenario(async () => {});
assert.equal(audio.started(), false, "a suspended context must not report playback started");
assert.equal(audio.playCalls(), 0);
assert.equal(audio.result()?.status, "failed");

audio = await audioScenario(() => new Promise(() => {}));
audio.clock.advance(8001);
assert.equal(audio.started(), false);
assert.equal(audio.result()?.status, "failed", "a stalled context resume must terminate playback");

// Run the shared production audio queue with arrivals during the pause and
// reentrant completion/cancellation. Lifecycle state-only tests miss this race.
function queueScenario(surface = "companion") {
  const clock = fakeClock();
  globalThis.window = clock;
  const harness = hookHarness();
  const played = [];
  const grant = { token: "grant-1", sessionId: "conversation-1", turnId: "turn-1" };
  const load = loader({
    react: harness.api,
    "./audio": {
      playAudioWithLipSync(path, _volume, settled, started) {
        played.push({ path, at: clock.now(), settled, started });
        return { stop: (reason) => settled({ status: "stopped", reason }) };
      },
    },
    "./audioSurfaceLease": {
      readAudioSurfaceOwner: () => surface,
      readStardustAudioGrant: () => grant,
      subscribeAudioSurfaceOwner: () => noop,
      subscribeStardustAudioGrant: () => noop,
    },
  });
  const { useCompanionAudio } = load("src/Service/useCompanionAudio.ts");
  const audio = harness.render(useCompanionAudio);
  return {
    clock, played, audio,
    play(path, callbacks = {}) {
      audio.playWav(path, { surface, sessionId: grant.sessionId,
        stardustGrantToken: grant.token, turnId: grant.turnId,
        speechId: "speech-1", pauseAfterMs: 400, ...callbacks });
    },
  };
}

for (const surface of ["companion", "stardust"]) {
  const q = queueScenario(surface);
  q.play("continuous-first.wav", { pauseAfterMs: 0 });
  q.play("continuous-next.wav", { pauseAfterMs: 0 });
  q.clock.advance(1000);
  q.played[0].settled({ status: "completed" });
  assert.equal(q.played.length, 2, "continuous beats start without an extra timer");
  assert.equal(q.played[1].at, 1000);
  q.played[1].settled({ status: "completed" });
}

for (const surface of ["companion", "stardust"]) {
  const q = queueScenario(surface);
  q.play("first.wav");
  q.clock.advance(1000);
  q.played[0].settled({ status: "completed" });
  q.clock.advance(100);
  q.play("second.wav");
  assert.equal(q.played.length, 1, "new arrivals cannot bypass the reserved pause");
  assert.equal(q.audio.getInterruptionRequest("direct_send").speech_id,
    surface === "companion" ? "speech-1" : undefined);
  q.clock.advance(299);
  assert.equal(q.played.length, 1);
  q.clock.advance(1);
  assert.equal(q.played[1].at, 1400);
  q.play("third.wav");
  q.played[1].settled({ status: "completed" });
  q.clock.advance(399);
  assert.equal(q.played.length, 2, "already queued segments also respect the pause");
  q.clock.advance(1);
  assert.equal(q.played[2].path, "third.wav");
}

{
  const q = queueScenario();
  q.play("first.wav", { onCompleted: () => q.play("callback.wav") });
  q.played[0].settled({ status: "completed" });
  assert.equal(q.played.length, 1, "reserve the pause before completion callbacks run");
  q.clock.advance(400);
  assert.equal(q.played[1].path, "callback.wav");
}

for (const reentrant of [false, true]) {
  const q = queueScenario();
  let stopped = 0;
  const replace = () => {
    q.audio.stopAudio("replacement");
    q.play("replacement.wav", { pauseAfterMs: 0 });
  };
  q.play("first.wav", reentrant ? { onCompleted: replace } : {});
  q.play("obsolete.wav", { onStopped: () => { stopped += 1; } });
  q.played[0].settled({ status: "completed" });
  if (!reentrant) { q.clock.advance(100); replace(); }
  assert.equal(stopped, 1);
  assert.equal(q.played[1].path, "replacement.wav");
  q.played[1].settled({ status: "completed" });
  q.play("following.wav");
  assert.equal(q.played[2].path, "following.wav", "old pauses must not delay a replacement");
  q.clock.advance(1000);
  assert.equal(q.played.length, 3, "cancelled timers must not replay stale segments");
}

// Waiting speech runs the production scheduler and audio queue together.
const flushPromises = () => new Promise((resolve) => setImmediate(resolve));
function waitingScenario(prepare) {
  const q = queueScenario();
  const shown = [];
  const requests = [];
  let available = true;
  let idle = true;
  let clears = 0;
  const { createWaitingSpeech } = loader()("src/Service/waitingSpeech.ts");
  const speech = createWaitingSpeech({
    now: q.clock.now, setTimer: q.clock.setTimeout, clearTimer: q.clock.clearTimeout,
    available: () => available,
    canPrepare: () => available && idle && !q.audio.hasActiveAudio(),
    playbackIntent: q.audio.currentPlaybackIntent,
    prepare: async (text, language) => {
      requests.push({ text, language });
      return prepare ? prepare(text, language) : `${language}-${requests.length}.wav`;
    },
    play: (path, turnId, onStarted, onSettled) => q.audio.playWaitingCue(path, {
      turnId, onStarted, onCompleted: onSettled, onFailed: onSettled, onStopped: onSettled,
    }),
    cancelPlayback: q.audio.cancelWaitingCue,
    show: (phrase) => shown.push(phrase.id),
    clear: () => { clears += 1; },
  });
  speech.configure("voice-A", "ja");
  return {
    ...q, speech, requests, shown, clears: () => clears,
    setAvailable(value) { available = value; },
    begin(id = "turn-wait") { idle = false; speech.begin(id); },
    async warm() {
      for (let i = 0; i < 3; i++) { q.clock.advance(3000); await flushPromises(); }
    },
    async warmAll() {
      for (let i = 0; i < 20; i++) { q.clock.advance(3000); await flushPromises(); }
    },
  };
}

{
  const w = waitingScenario();
  await w.warm();
  assert.equal(w.requests.length, 3);
  w.begin();
  w.clock.advance(1499);
  assert.equal(w.played.length, 0);
  w.clock.advance(1);
  assert.equal(w.played.length, 1);
  assert.equal(w.shown.length, 0, "buffering must not show a spoken cue");
  w.played[0].started();
  assert.deepEqual(w.shown, ["hmm"]);
  assert.equal(w.audio.getInterruptionRequest("direct_send").turn_id, undefined,
    "an acknowledgement must not count as interrupted answer playback");
  w.speech.answerReady();
  assert.equal(w.clears(), 1);
  w.play("reply.wav", { pauseAfterMs: 0 });
  assert.equal(w.played.length, 1, "audible cue finishes naturally before reply");
  w.clock.advance(250);
  w.played[0].settled({ status: "completed" });
  assert.equal(w.played[1].path, "reply.wav");
  assert.equal(w.played[1].at, w.clock.now(), "no added silence after the cue");
  assert.equal(w.clears(), 1, "cue completion cannot erase the answer bubble");
  w.played[1].settled({ status: "completed" });
  w.clock.advance(30000);
  assert.equal(w.played.length, 2, "one cue per turn, never a loop");
  assert.equal(w.requests.length, 3, "waiting never dispatches synthesis");
}

for (const action of ["answer", "cancel", "mute", "replace", "dispose", "identity"]) {
  const w = waitingScenario(); await w.warm(); w.begin(); w.clock.advance(1000);
  if (action === "answer") w.speech.answerReady();
  if (action === "cancel") w.speech.cancel();
  if (action === "mute") w.setAvailable(false);
  if (action === "replace") w.audio.stopAudio("replacement");
  if (action === "dispose") w.speech.dispose();
  if (action === "identity") w.speech.configure("voice-B", "zh");
  w.clock.advance(10000);
  assert.equal(w.played.length, 0, `${action} invalidates the waiting deadline`);
}

{
  const w = waitingScenario(); await w.warm(); w.begin(); w.clock.advance(1500);
  w.play("fast-reply.wav", { pauseAfterMs: 0 });
  assert.equal(w.played[1].path, "fast-reply.wav", "reply cancels a buffering cue immediately");
  w.played[0].started();
  assert.equal(w.shown.length, 0, "a stale media callback cannot reveal a cancelled cue");
}
{
  const w = waitingScenario(); await w.warm(); w.begin(); w.clock.advance(1500);
  w.played[0].started(); w.speech.cancel();
  assert.equal(w.audio.hasActiveAudio(), false, "explicit cancellation stops audible cue");
  assert.equal(w.clears(), 1);
}
{
  const w = waitingScenario(); await w.warm();
  w.play("real-reply.wav"); w.begin(); w.clock.advance(1500);
  w.played[0].settled({ status: "completed" }); w.clock.advance(30000);
  assert.equal(w.played.length, 1, "waiting speech cannot queue behind a reply");
}
{
  const w = waitingScenario(); w.begin(); w.clock.advance(1500);
  assert.equal(w.played.length, 0); assert.equal(w.requests.length, 0, "cold cache is silent");
}
{
  const w = waitingScenario(() => Promise.reject(new Error("provider unavailable")));
  await w.warm(); w.begin(); w.clock.advance(1500);
  assert.equal(w.played.length, 0, "preparation failure is optional and silent");
}
{
  let resolvePreparation;
  const w = waitingScenario(() => new Promise((resolve) => { resolvePreparation = resolve; }));
  w.clock.advance(3000);
  w.speech.configure("voice-B", "zh");
  resolvePreparation("obsolete-voice.wav"); await flushPromises();
  w.begin(); w.clock.advance(1500);
  assert.equal(w.played.length, 0, "late preparation cannot publish into a new voice cache");
}
{
  // Consecutive turns each get a cue (no cross-turn cooldown) and never
  // repeat the previous turn's phrase.
  const w = waitingScenario(); await w.warm(); w.begin("first"); w.clock.advance(1500);
  w.played[0].started(); w.played[0].settled({ status: "completed" }); w.speech.answerReady();
  w.begin("second"); w.clock.advance(1500);
  assert.equal(w.played.length, 2, "a nearby turn still gets a waiting cue");
  w.played[1].started();
  assert.deepEqual(w.shown, ["hmm", "thinking"], "adjacent audible cues use different phrases");
  w.played[1].settled({ status: "completed" }); w.speech.answerReady();
  w.begin("second"); w.clock.advance(1500);
  assert.equal(w.played.length, 2, "duplicate begin cannot rearm a completed turn");
  w.begin("third"); w.clock.advance(1500); w.played[2].started();
  assert.deepEqual(w.shown, ["hmm", "thinking", "moment"], "prepared phrases rotate");
  w.played[2].started();
  assert.equal(w.shown.length, 3, "buffer recovery does not repeat a cue presentation");
}
{
  // A long silent wait is covered by up to three paced cues, then stays quiet.
  const w = waitingScenario(); await w.warmAll();
  assert.equal(w.requests.length, 11, "the whole phrase pool is prepared while idle");
  const t0 = w.clock.now(); w.begin("slow-think");
  w.clock.advance(1500); assert.equal(w.played.length, 1);
  w.played[0].started(); w.clock.advance(800); w.played[0].settled({ status: "completed" });
  // Ended at 2.3 s: the 2.5 s gap outweighs the 4.5 s earliest slot.
  w.clock.advance(2499); assert.equal(w.played.length, 1, "second cue waits for the pacing gap");
  w.clock.advance(1); assert.equal(w.played.length, 2);
  assert.equal(w.played[1].at - t0, 4800);
  w.played[1].started(); w.clock.advance(1000); w.played[1].settled({ status: "completed" });
  // Ended at 5.8 s: the 9 s earliest slot outweighs the gap.
  w.clock.advance(3199); assert.equal(w.played.length, 2);
  w.clock.advance(1); assert.equal(w.played.length, 3, "third cue at the 9 s mark");
  assert.equal(w.played[2].at - t0, 9000);
  w.played[2].started();
  assert.equal(new Set(w.shown).size, 3, "no phrase repeats within a turn");
  assert(["patience", "still", "slow"].includes(w.shown[2]), "a long wait uses a lingering phrase");
  w.played[2].settled({ status: "completed" }); w.clock.advance(30000);
  assert.equal(w.played.length, 3, "at most three cues per turn");
  assert.equal(w.requests.length, 11, "waiting never dispatches synthesis");
}
{
  // Reply text with voice confirmed: keep covering the first synthesis until
  // reply audio exists; voicing cues do not cover the reply text.
  const w = waitingScenario(); await w.warmAll();
  w.begin("voiced"); w.clock.advance(1500); w.played[0].started();
  assert.deepEqual(w.shown, ["hmm"]);
  w.clock.advance(300); w.speech.speechStarted(); w.speech.textArrived();
  assert.equal(w.clears(), 1, "reply text replaces the thinking overlay");
  w.played[0].settled({ status: "completed" });
  w.clock.advance(2700);
  assert.equal(w.played.length, 2, "text arrival does not end waiting while voice is synthesizing");
  w.played[1].started();
  assert.equal(w.shown.length, 1, "voicing cues are audio only");
  const spoken = w.requests[Number(w.played[1].path.match(/-(\d+)\.wav$/)[1]) - 1].text;
  assert(["言葉を選んでいるところです。", "もうすぐですよ。", "ええと、つまりですね……。"].includes(spoken),
    `voicing cue comes from the voicing pool, got ${spoken}`);
  w.speech.answerReady();
  w.play("first-segment.wav", { pauseAfterMs: 0 });
  assert.equal(w.played.length, 2, "an audible voicing cue finishes before the reply");
  w.clock.advance(400); w.played[1].settled({ status: "completed" });
  assert.equal(w.played[2].path, "first-segment.wav");
  assert.equal(w.played[2].at, w.clock.now(), "no added silence before the reply");
  w.clock.advance(30000); assert.equal(w.played.length, 3);
}
{
  // Voice on but no speech operation follows the text: stop after the grace.
  const w = waitingScenario(); await w.warmAll();
  w.begin("text-only"); w.clock.advance(1000); w.speech.textArrived();
  w.clock.advance(2500);
  w.clock.advance(30000);
  assert.equal(w.played.length, 0, "no cue when no voice is coming");
}
{
  // Speech confirmed before the text arrives goes straight to synthesizing.
  const w = waitingScenario(); await w.warmAll();
  w.begin("early-speech"); w.speech.speechStarted(); w.clock.advance(800); w.speech.textArrived();
  w.clock.advance(5000);
  assert.equal(w.played.length, 1, "early speech confirmation keeps waiting through synthesis");
}
{
  // Idle retires only a turn that never produced reply text.
  const w = waitingScenario(); await w.warmAll();
  w.begin("idle-voiced"); w.speech.speechStarted(); w.speech.textArrived(); w.speech.idle();
  w.clock.advance(1500); assert.equal(w.played.length, 1, "status ready between text and voice keeps waiting");
  w.speech.answerReady();
  const t = waitingScenario(); await t.warmAll();
  t.begin("idle-thinking"); t.speech.idle(); t.clock.advance(30000);
  assert.equal(t.played.length, 0, "an idle runtime ends a turn without reply text");
}
{
  // The horizon bounds a stalled turn even when cues settle late.
  const w = waitingScenario(); await w.warmAll();
  w.begin("stalled"); w.clock.advance(1500); w.played[0].started();
  w.clock.advance(18500); w.played[0].settled({ status: "completed" });
  w.clock.advance(30000);
  assert.equal(w.played.length, 1, "no cue starts after the waiting horizon");
}
{
  // A reply already playing refuses a cue; the turn then stays quiet.
  const w = waitingScenario(); await w.warmAll();
  w.play("reply-already.wav"); w.begin("busy"); w.clock.advance(1500);
  w.played[0].settled({ status: "completed" }); w.clock.advance(30000);
  assert.equal(w.played.length, 1, "waiting speech cannot queue behind a reply");
}
for (const language of ["ja", "zh", "en"]) {
  const w = waitingScenario(); w.speech.configure(`voice-${language}`, language); await w.warm();
  assert(w.requests.every((request) => request.language === language));
  assert.equal(w.requests[0].text, { ja: "えっと。", zh: "嗯……", en: "Hmm." }[language]);
}
{
  const events = [];
  const s = companionScenario({
    begin: (turn) => events.push(["begin", turn]),
    textArrived: () => events.push(["text"]), speechStarted: () => events.push(["speech"]),
    answerReady: () => events.push(["answer"]), cancel: () => events.push(["cancel"]),
  });
  s.begin();
  assert.deepEqual(events.slice(0, 2), [["begin", "turn-original"], ["text"]],
    "the routed first Companion beat hands waiting over to the voice phase");
  s.emit(false, "", "failed");
  assert(events.some(([event]) => event === "cancel"), "dialogue failure cancels waiting");
}
console.log("cached waiting speech phases, pacing, voice coverage, priority, invalidation and lifecycle checks passed");

// Exercise the React adapter and its existing service.tts command boundary.
{
  const q = queueScenario();
  const harness = hookHarness();
  const requests = [];
  let online = false;
  const load = loader({
    react: harness.api,
    "./audioSurfaceLease": { readAudioSurfaceOwner: () => "companion", subscribeAudioSurfaceOwner: () => noop },
    "./commandBus": {
      commandBus: { getTtsServiceStatus: async () => [{ service: "style-bert-vits2-jpextra", online }] },
      dispatchProtocolPayload: async (target, kind, payload) => {
        requests.push({ target, kind, payload }); return { wav_path: "prepared-cue.wav" };
      },
    },
  });
  const { useCompanionWaitingSpeech } = load("src/Service/useCompanionWaitingSpeech.ts");
  const options = {
    audio: q.audio, voiceEnabled: true, statusText: "ready", wardrobeIdentity: "skin-A",
    config: {
      tts_primary: { provider: "Style-Bert-VITS2-JPEXTRA", model: "selected-model" },
      companion: { tts_speech_language: "zh", session_id: "default", display_primary_language: "zh",
        display_subtitle_language: "ja", display_subtitle_enabled: true },
    },
  };
  const render = () => harness.render(() => useCompanionWaitingSpeech(options));
  let cues = render();
  q.clock.advance(3000); await flushPromises();
  assert.equal(requests.length, 0, "optional preparation must not start a cold engine");
  online = true; q.clock.advance(30000); await flushPromises();
  assert.equal(requests.length, 1, "a warming engine can recover on a bounded retry");
  assert.deepEqual(requests[0], {
    target: "service.tts", kind: "speech_synthesize",
    payload: { text: "えっと。", mood: "Normal", language: "ja",
      provider: "Style-Bert-VITS2-JPEXTRA", model: "selected-model" },
  });
  options.statusText = "thinking"; cues = render(); cues.begin("turn-adapter");
  q.clock.advance(1500); q.played[0].started(); cues = render();
  assert.deepEqual(cues.bubble, { text: "嗯……", subtitle: "えっと。" });
  cues.answerReady(); cues = render();
  assert.equal(cues.bubble, null, "the temporary overlay clears independently of reply text");
  q.played[0].settled({ status: "completed" });
  options.wardrobeIdentity = "skin-B"; cues = render(); q.clock.advance(16000);
  cues.begin("new-wardrobe"); q.clock.advance(1500);
  assert.equal(q.played.length, 1, "wardrobe change invalidates cached audio immediately");
  options.voiceEnabled = false; cues = render(); q.clock.advance(30000);
  assert.equal(requests.length, 1, "muting cannot dispatch idle preparation");
}
console.log("waiting speech React adapter, language, idle preparation and overlay checks passed");

const languageTemplate = readFileSync(resolve(root, "../../Config/prompts/dialogue.yaml"), "utf8");
assert(languageTemplate.includes("末尾固定的当前表面输出协议"));
assert(!languageTemplate.includes("具体字段和顺序只遵循末尾固定的 elaina.stardust.conversation-beat.v1"));

console.log("companion speech ownership, audible status, and prompt contract checks passed");
