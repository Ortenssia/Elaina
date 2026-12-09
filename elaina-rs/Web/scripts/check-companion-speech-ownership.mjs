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

function companionScenario() {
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

const languageTemplate = readFileSync(resolve(root, "../../Config/prompts/dialogue.yaml"), "utf8");
assert(languageTemplate.includes("末尾固定的当前表面输出协议"));
assert(!languageTemplate.includes("具体字段和顺序只遵循末尾固定的 elaina.stardust.conversation-beat.v1"));

// Dialogue bubble auto-hide regressions: empty speech completion must return to
// ready and schedule hide; hovering pauses dismissal and moving away resumes.
{
  const bubbleClock = fakeClock();
  globalThis.window = bubbleClock;
  globalThis.clearTimeout = bubbleClock.clearTimeout;
  const bubbleHarness = hookHarness();
  const loadBubbles = loader({ react: bubbleHarness.api });
  const { useCompanionSpeechBubbles } = loadBubbles("src/Service/useCompanionSpeechBubbles.ts");
  let api;
  const renderBubbles = () => { api = bubbleHarness.render(() => useCompanionSpeechBubbles()); return api; };
  renderBubbles();
  api.setBubbleText("这是一段对话回复。");
  api.setBubbleVisible(true);
  renderBubbles();
  api.ensureBubbleAutoHide("这是一段对话回复。", 4000);
  api.setBubbleHovered(true);
  bubbleClock.advance(10000);
  assert.equal(renderBubbles().bubbleVisible, true, "hovering the bubble must pause auto-hide");
  api.setBubbleHovered(false);
  bubbleClock.advance(3499);
  assert.equal(renderBubbles().bubbleVisible, true, "leaving the bubble grants a short reading grace");
  bubbleClock.advance(2);
  assert.equal(renderBubbles().bubbleVisible, false, "bubble must auto-hide after hover leave");
}
{
  const silentSpeech = companionScenario();
  silentSpeech.begin();
  silentSpeech.startSpeech();
  silentSpeech.finish();
  silentSpeech.emit(true, "", "finished");
  assert.equal(silentSpeech.status(), "ready", "empty speech completion must return status to ready");
}

console.log("companion speech ownership, audible status, bubble auto-hide, and prompt contract checks passed");
