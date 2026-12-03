export type MouthVowel = "closed" | "a" | "i" | "u" | "e" | "o";

export interface MouthShapeFrame {
  open: number;
  form: number;
  vowel: MouthVowel;
}

export interface MouthSignal {
  read: () => number;
  readShape?: () => MouthShapeFrame;
}

export interface WritableMouthSignal extends MouthSignal {
  publish: (value: number, form?: number) => void;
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

  return {
    read: () => currentValue,
    readShape: () => ({
      open: currentValue,
      form: currentForm,
      vowel: classifyMouthVowel(currentValue, currentForm),
    }),
    publish: (value, form) => {
      currentValue = normalizeMouthLevel(value);
      currentForm = currentValue <= 0.02 ? 0 : normalizeMouthForm(form);
    },
    reset: () => {
      currentValue = 0;
      currentForm = 0;
    },
  };
};
