export type WaitingSpeechLanguage = "zh" | "ja" | "en";

export interface WaitingPhrase {
  id: string;
  zh: string;
  ja: string;
  en: string;
}

export const WAITING_PHRASES: readonly WaitingPhrase[] = [
  { id: "hmm", zh: "嗯……", ja: "えっと。", en: "Hmm." },
  { id: "thinking", zh: "让我想想。", ja: "うーん。", en: "Let me think." },
  { id: "moment", zh: "稍等一下。", ja: "ちょっと待ってね。", en: "One moment." },
];

export interface WaitingSpeechControl {
  begin: (turnId: string) => void;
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
}

/** Ephemeral presentation only: the deadline reads cached paths and never synthesizes. */
export function createWaitingSpeech(ports: WaitingSpeechPorts) {
  let identity = "";
  let language: WaitingSpeechLanguage = "ja";
  let revision = 0;
  let disposed = false;
  let preparationPending = false;
  let preparationTimer: number | null = null;
  let waitingTimer: number | null = null;
  let turnId: string | null = null;
  let lastTurnId: string | null = null;
  let visibleTurn: string | null = null;
  let lastPhrase = "";
  let lastPlayedAt = -Infinity;
  let nextPreparationAt = 0;
  const cached = new Map<string, string>();
  const attempts = new Map<string, number>();

  const clearPresentation = () => {
    if (visibleTurn === null) return;
    visibleTurn = null;
    ports.clear();
  };
  const clearWaitingTimer = () => {
    if (waitingTimer !== null) ports.clearTimer(waitingTimer);
    waitingTimer = null;
  };
  const stop = (finishStarted: boolean) => {
    clearWaitingTimer();
    turnId = null;
    clearPresentation();
    ports.cancelPlayback(finishStarted);
  };

  const refresh = () => {
    if (preparationTimer !== null) ports.clearTimer(preparationTimer);
    preparationTimer = null;
    if (disposed || !identity || turnId || preparationPending || !ports.canPrepare()) return;
    const phrase = WAITING_PHRASES.find((entry) => !cached.has(entry.id) && (attempts.get(entry.id) ?? 0) < 3);
    if (!phrase) return;
    const scheduledRevision = revision;
    preparationTimer = ports.setTimer(() => {
      preparationTimer = null;
      if (disposed || revision !== scheduledRevision || turnId || !ports.canPrepare()) return;
      preparationPending = true;
      attempts.set(phrase.id, (attempts.get(phrase.id) ?? 0) + 1);
      nextPreparationAt = ports.now() + 30000;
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
    }, Math.max(3000, nextPreparationAt - ports.now()));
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
      turnId = nextTurnId;
      refresh();
      if (!ports.available()) return;
      const intent = ports.playbackIntent();
      const scheduledRevision = revision;
      waitingTimer = ports.setTimer(() => {
        waitingTimer = null;
        if (
          disposed || revision !== scheduledRevision || turnId !== nextTurnId
          || intent !== ports.playbackIntent() || !ports.available()
          || ports.now() - lastPlayedAt < 15000
        ) return;
        const lastIndex = WAITING_PHRASES.findIndex((entry) => entry.id === lastPhrase);
        const phrase = WAITING_PHRASES.map((_, offset) => (
          WAITING_PHRASES[(lastIndex + 1 + offset) % WAITING_PHRASES.length]
        )).find((entry) => cached.has(entry.id) && entry.id !== lastPhrase);
        if (!phrase) return;
        let started = false;
        ports.play(cached.get(phrase.id)!, nextTurnId, () => {
          if (started || turnId !== nextTurnId || revision !== scheduledRevision) return;
          started = true;
          lastPhrase = phrase.id;
          lastPlayedAt = ports.now();
          visibleTurn = nextTurnId;
          ports.show(phrase);
        }, () => {
          if (visibleTurn === nextTurnId) clearPresentation();
        });
      }, 1500);
    },
    answerReady() { stop(true); refresh(); },
    cancel() { stop(false); refresh(); },
    dispose() {
      disposed = true;
      revision += 1;
      stop(false);
      if (preparationTimer !== null) ports.clearTimer(preparationTimer);
      preparationTimer = null;
    },
  };
}
