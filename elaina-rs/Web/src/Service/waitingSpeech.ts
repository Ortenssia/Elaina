export type WaitingSpeechLanguage = "zh" | "ja" | "en";

/**
 * When a cue fits:
 * - thinking: no reply text yet;
 * - voicing: reply text exists and the voice is still being synthesized;
 * - lingering: the wait has become long (third cue).
 */
export type WaitingPhase = "thinking" | "voicing" | "lingering";

export interface WaitingPhrase {
  id: string;
  phase: WaitingPhase;
  zh: string;
  ja: string;
  en: string;
}

/** Preparation order is list order: the first thinking cues matter most. */
export const WAITING_PHRASES: readonly WaitingPhrase[] = [
  { id: "hmm", phase: "thinking", zh: "嗯……", ja: "えっと。", en: "Hmm." },
  { id: "thinking", phase: "thinking", zh: "让我想想。", ja: "うーん。", en: "Let me think." },
  { id: "moment", phase: "thinking", zh: "稍等一下。", ja: "ちょっと待ってね。", en: "One moment." },
  { id: "words", phase: "voicing", zh: "我在斟酌措辞呢。", ja: "言葉を選んでいるところです。", en: "I'm choosing my words." },
  { id: "almost", phase: "voicing", zh: "马上就好。", ja: "もうすぐですよ。", en: "Almost there." },
  { id: "well", phase: "thinking", zh: "这个嘛……", ja: "そうですねえ……。", en: "Well..." },
  { id: "ponder", phase: "thinking", zh: "唔，让我稍微想一下。", ja: "ふむ、少し考えさせて。", en: "Hm, give me a second." },
  { id: "sothen", phase: "voicing", zh: "嗯，也就是说……", ja: "ええと、つまりですね……。", en: "So, in other words..." },
  { id: "patience", phase: "lingering", zh: "让你久等啦。", ja: "待たせてごめんなさいね。", en: "Sorry to keep you waiting." },
  { id: "still", phase: "lingering", zh: "我还在认真想呢。", ja: "まだ考えてますよ、ちゃんと。", en: "I'm still thinking, properly." },
  { id: "slow", phase: "lingering", zh: "今天魔力运转得有点慢呢。", ja: "今日はちょっと、魔力の巡りが遅いみたい。", en: "My magic is a little slow today." },
];

/** Earliest start of the n-th cue, measured from the start of the turn. */
export const WAITING_CUE_EARLIEST_MS = [1500, 4500, 9000] as const;
/** Faster micro-breath cue schedule opted in when low-latency native TTS is active. */
export const FAST_NATIVE_CUE_EARLIEST_MS = [450, 3200, 7500] as const;
/** Curated micro-breath cues for sub-second native TTS turn cushioning. */
export const MICRO_BREATH_PHRASES: readonly WaitingPhrase[] = [
  { id: "breath_fufu", phase: "thinking", zh: "呵呵……", ja: "ふふっ……。", en: "Hehe..." },
  { id: "breath_haa", phase: "thinking", zh: "呼……", ja: "はぁ……。", en: "Sigh..." },
  { id: "breath_soudesu", phase: "thinking", zh: "这个嘛……", ja: "そうですねぇ……。", en: "Well..." },
];
/** Silence kept between the end of one cue and the start of the next. */
export const WAITING_CUE_GAP_MS = 2500;
/** After this, no new cue starts in the turn. */
export const WAITING_HORIZON_MS = 20000;
/** Reply text arrived with voice on: the speech operation must start by then. */
export const WAITING_VOICE_GRACE_MS = 2500;
/** A cue started after this much waiting uses the lingering phrases. */
export const WAITING_LINGER_AFTER_MS = 8000;
const PREPARE_IDLE_DELAY_MS = 3000;
const PREPARE_NEXT_DELAY_MS = 250;
const PREPARE_RETRY_DELAY_MS = 30000;
const PREPARE_MAX_ATTEMPTS = 3;

export interface WaitingSpeechControl {
  begin: (turnId: string) => void;
  textArrived: () => void;
  speechStarted: () => void;
  answerReady: () => void;
  cancel: () => void;
}

interface WaitingSpeechPorts {
  now: () => number;
  setTimer: (callback: () => void, delay: number) => number;
  clearTimer: (timer: number) => void;
  available: () => boolean;
  canPrepare: () => boolean;
  playbackIntent: () => number;
  prepare: (text: string, language: WaitingSpeechLanguage) => Promise<string>;
  play: (path: string, turnId: string, onStarted: () => void, onSettled: () => void) => boolean;
  cancelPlayback: (finishStarted: boolean) => void;
  show: (phrase: WaitingPhrase) => void;
  clear: () => void;
  earliestCueMs?: readonly number[];
}

type TurnStage = "thinking" | "voice_pending" | "synthesizing";

interface Turn {
  id: string;
  startedAt: number;
  intent: number;
  stage: TurnStage;
  voiceConfirmed: boolean;
  cues: number;
  used: Set<string>;
  playing: boolean;
  lastEndedAt: number;
}

/**
 * Ephemeral presentation only: cue deadlines read cached paths and never
 * synthesize. Waiting lasts until reply audio exists, not merely reply text,
 * so the first TTS inference is covered; it ends early whenever it becomes
 * clear that no voice is coming.
 */
export function createWaitingSpeech(ports: WaitingSpeechPorts) {
  let identity = "";
  let language: WaitingSpeechLanguage = "ja";
  let revision = 0;
  let disposed = false;
  let preparationPending = false;
  let preparationTimer: number | null = null;
  let cueTimer: number | null = null;
  let graceTimer: number | null = null;
  let turn: Turn | null = null;
  let lastTurnId: string | null = null;
  let visibleTurn: string | null = null;
  let lastPhrase = "";
  let nextPreparationAt = 0;
  const cached = new Map<string, string>();
  const attempts = new Map<string, number>();

  const clearTimer = (timer: number | null) => { if (timer !== null) ports.clearTimer(timer); };
  const clearPresentation = () => {
    if (visibleTurn === null) return;
    visibleTurn = null;
    ports.clear();
  };
  const stop = (finishStarted: boolean) => {
    clearTimer(cueTimer); cueTimer = null;
    clearTimer(graceTimer); graceTimer = null;
    turn = null;
    clearPresentation();
    ports.cancelPlayback(finishStarted);
  };

  const refresh = () => {
    clearTimer(preparationTimer);
    preparationTimer = null;
    if (disposed || !identity || turn || preparationPending || !ports.canPrepare()) return;
    const phrase = WAITING_PHRASES.find((entry) => !cached.has(entry.id)
      && (attempts.get(entry.id) ?? 0) < PREPARE_MAX_ATTEMPTS);
    if (!phrase) return;
    const scheduledRevision = revision;
    const delay = nextPreparationAt > 0 ? nextPreparationAt - ports.now()
      : cached.size === 0 ? PREPARE_IDLE_DELAY_MS : PREPARE_NEXT_DELAY_MS;
    preparationTimer = ports.setTimer(() => {
      preparationTimer = null;
      if (disposed || revision !== scheduledRevision || turn || !ports.canPrepare()) return;
      preparationPending = true;
      attempts.set(phrase.id, (attempts.get(phrase.id) ?? 0) + 1);
      nextPreparationAt = ports.now() + PREPARE_RETRY_DELAY_MS;
      void ports.prepare(phrase[language], language).then((path) => {
        if (!disposed && revision === scheduledRevision && path) {
          cached.set(phrase.id, path);
          nextPreparationAt = 0;
        }
      }).catch(() => {
        // Optional speech must not surface an error or delay the real answer.
      }).finally(() => {
        preparationPending = false;
        refresh();
      });
    }, Math.max(PREPARE_NEXT_DELAY_MS, delay));
  };

  const pickPhrase = (active: Turn): WaitingPhrase | null => {
    const waited = ports.now() - active.startedAt;
    const phase: WaitingPhase = active.cues >= 2 && waited >= WAITING_LINGER_AFTER_MS ? "lingering"
      : active.stage === "thinking" ? "thinking" : "voicing";
    const usable = (entry: WaitingPhrase) => cached.has(entry.id) && !active.used.has(entry.id)
      && entry.id !== lastPhrase;
    const start = WAITING_PHRASES.findIndex((entry) => entry.id === lastPhrase) + 1;
    const rotated = WAITING_PHRASES.map((_, offset) => WAITING_PHRASES[(start + offset) % WAITING_PHRASES.length]);
    // Prefer the phase that fits; any unused cached cue beats silence.
    return rotated.find((entry) => entry.phase === phase && usable(entry))
      ?? rotated.find((entry) => entry.phase === "thinking" && usable(entry))
      ?? rotated.find(usable)
      ?? null;
  };

  const scheduleCue = () => {
    clearTimer(cueTimer);
    cueTimer = null;
    const active = turn;
    const cueSchedule = ports.earliestCueMs ?? WAITING_CUE_EARLIEST_MS;
    if (!active || active.playing || active.cues >= cueSchedule.length) return;
    const due = Math.max(active.startedAt + cueSchedule[active.cues],
      active.lastEndedAt + WAITING_CUE_GAP_MS);
    if (due - active.startedAt > WAITING_HORIZON_MS) return;
    const scheduledRevision = revision;
    cueTimer = ports.setTimer(() => {
      cueTimer = null;
      if (disposed || revision !== scheduledRevision || turn !== active) return;
      if (active.intent !== ports.playbackIntent() || !ports.available()) return;
      if (active.stage === "voice_pending" && !active.voiceConfirmed) return;
      const phrase = pickPhrase(active);
      if (!phrase) return;
      active.used.add(phrase.id);
      active.cues += 1;
      active.playing = true;
      let started = false;
      let settled = false;
      const accepted = ports.play(cached.get(phrase.id)!, active.id, () => {
        if (started || turn !== active || revision !== scheduledRevision) return;
        started = true;
        lastPhrase = phrase.id;
        // Reply text is already on screen once it has arrived.
        if (active.stage === "thinking") {
          visibleTurn = active.id;
          ports.show(phrase);
        }
      }, () => {
        if (settled) return;
        settled = true;
        if (visibleTurn === active.id) clearPresentation();
        if (turn !== active) return;
        active.playing = false;
        active.lastEndedAt = ports.now();
        scheduleCue();
      });
      if (!accepted) {
        // Audio is busy with something that is not a cue: stay quiet.
        active.playing = false;
        active.cues = WAITING_CUE_EARLIEST_MS.length;
      }
    }, Math.max(0, due - ports.now()));
  };

  return {
    configure(nextIdentity: string, nextLanguage: WaitingSpeechLanguage) {
      if (identity === nextIdentity && language === nextLanguage) return;
      stop(false);
      identity = nextIdentity;
      language = nextLanguage;
      revision += 1;
      lastTurnId = null;
      cached.clear();
      attempts.clear();
      nextPreparationAt = 0;
      refresh();
    },
    refresh,
    begin(nextTurnId: string) {
      if (disposed || nextTurnId === lastTurnId) return;
      stop(false);
      lastTurnId = nextTurnId;
      turn = {
        id: nextTurnId, startedAt: ports.now(), intent: ports.playbackIntent(), stage: "thinking",
        voiceConfirmed: false, cues: 0, used: new Set(), playing: false, lastEndedAt: -Infinity,
      };
      refresh();
      if (!ports.available()) { turn = null; return; }
      scheduleCue();
    },
    /** Reply text arrived. Keep waiting only if a voice is coming. */
    textArrived() {
      const active = turn;
      if (!active || active.stage !== "thinking") return;
      clearPresentation();
      if (!ports.available()) { stop(true); refresh(); return; }
      active.stage = active.voiceConfirmed ? "synthesizing" : "voice_pending";
      if (active.stage === "voice_pending") {
        const scheduledRevision = revision;
        graceTimer = ports.setTimer(() => {
          graceTimer = null;
          if (turn === active && revision === scheduledRevision && !active.voiceConfirmed) {
            stop(true); refresh();
          }
        }, WAITING_VOICE_GRACE_MS);
      }
      scheduleCue();
    },
    /** The speech operation for this turn started synthesizing. */
    speechStarted() {
      const active = turn;
      if (!active) return;
      active.voiceConfirmed = true;
      if (active.stage === "voice_pending") {
        active.stage = "synthesizing";
        clearTimer(graceTimer); graceTimer = null;
        scheduleCue();
      }
    },
    /** Reply audio exists (or the turn produced a terminal voice outcome). */
    answerReady() { stop(true); refresh(); },
    /** Runtime went idle: ends a turn that never produced reply text. */
    idle() {
      if (turn?.stage === "thinking") { stop(true); }
      refresh();
    },
    cancel() { stop(false); refresh(); },
    dispose() {
      disposed = true;
      revision += 1;
      stop(false);
      clearTimer(preparationTimer);
      preparationTimer = null;
    },
  };
}
