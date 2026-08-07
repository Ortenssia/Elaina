export interface MouthSignal {
  read: () => number;
}

export interface WritableMouthSignal extends MouthSignal {
  publish: (value: number) => void;
  reset: () => void;
}

const normalizeMouthLevel = (value: number) => {
  if (!Number.isFinite(value)) return 0;
  return Math.min(1, Math.max(0, value));
};

export const createMouthSignal = (initialValue = 0): WritableMouthSignal => {
  let currentValue = normalizeMouthLevel(initialValue);

  return {
    read: () => currentValue,
    publish: (value) => {
      currentValue = normalizeMouthLevel(value);
    },
    reset: () => {
      currentValue = 0;
    },
  };
};
