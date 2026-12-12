export type MouthVowel = "closed" | "a" | "i" | "u" | "e" | "o";

export interface MouthShapeFrame {
  open: number;
  form: number;
  vowel: MouthVowel;
}

export interface AudioPlaybackSyncState {
  active: boolean;
  wavPath: string | null;
  nonce: number;
}

export interface MouthSignal {
  read: () => number;
  readShape?: () => MouthShapeFrame;
  readPlaybackState?: () => AudioPlaybackSyncState;
  subscribe?: (listener: () => void) => () => void;
}

export interface WritableMouthSignal extends MouthSignal {
  publish: (value: number, form?: number) => void;
  setPlaybackState?: (active: boolean, wavPath?: string | null) => void;
  reset: () => void;
}

const normalizeMouthLevel = (value: number) => {
  if (!Number.isFinite(value)) return 0;
  return Math.min(1, Math.max(0, value));
};

const normalizeMouthForm = (value: number | undefined) => {
  if (typeof value !== "number" || !Number.isFinite(value)) return 0;
  return Math.min(1, Math.max(-1, value));
};

export const classifyMouthVowel = (open: number, form: number): MouthVowel => {
  if (open <= 0.05) return "closed";
  if (form <= -0.35) return open > 0.46 ? "o" : "u";
  if (form >= 0.35) return open > 0.44 ? "e" : "i";
  return "a";
};

export const createMouthSignal = (initialValue = 0): WritableMouthSignal => {
  let currentValue = normalizeMouthLevel(initialValue);
  let currentForm = 0;
  let playbackActive = false;
  let playbackWavPath: string | null = null;
  let playbackNonce = 0;
  const listeners = new Set<() => void>();

  const notify = () => {
    listeners.forEach((listener) => {
      try {
        listener();
      } catch {
        // Ignore subscriber errors inside audio frame loop.
      }
    });
  };

  return {
    read: () => currentValue,
    readShape: () => ({
      open: currentValue,
      form: currentForm,
      vowel: classifyMouthVowel(currentValue, currentForm),
    }),
    readPlaybackState: () => ({
      active: playbackActive,
      wavPath: playbackWavPath,
      nonce: playbackNonce,
    }),
    subscribe: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    publish: (value, form) => {
      const nextValue = normalizeMouthLevel(value);
      const nextForm = nextValue <= 0.02 ? 0 : normalizeMouthForm(form);
      const changed = nextValue !== currentValue || nextForm !== currentForm;
      currentValue = nextValue;
      currentForm = nextForm;
      if (changed && listeners.size > 0) notify();
    },
    setPlaybackState: (active, wavPath = null) => {
      const normalizedPath = active && wavPath ? wavPath : null;
      const nextNonce = active ? playbackNonce + 1 : 0;
      const changed =
        playbackActive !== active
        || playbackWavPath !== normalizedPath
        || (active && nextNonce !== playbackNonce);
      playbackActive = active;
      playbackWavPath = normalizedPath;
      playbackNonce = nextNonce;
      if (!active) {
        currentValue = 0;
        currentForm = 0;
      }
      if (changed && listeners.size > 0) notify();
    },
    reset: () => {
      const changed =
        currentValue !== 0
        || currentForm !== 0
        || playbackActive
        || playbackWavPath !== null
        || playbackNonce !== 0;
      currentValue = 0;
      currentForm = 0;
      playbackActive = false;
      playbackWavPath = null;
      playbackNonce = 0;
      if (changed && listeners.size > 0) notify();
    },
  };
};
