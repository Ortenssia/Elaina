export interface SettingsSliceRefresh {
  name: string;
  refresh: () => Promise<void>;
}

/** Apply each independent read before reporting failures in other slices. */
export const refreshSettingsSlices = async (slices: SettingsSliceRefresh[]) => {
  const results = await Promise.allSettled(slices.map((slice) => Promise.resolve().then(slice.refresh)));
  return results.flatMap((result, index) => result.status === "rejected"
    ? [`${slices[index].name}: ${String(result.reason)}`]
    : []);
};

export const requireSettingsSlices = async (slices: SettingsSliceRefresh[]) => {
  const failures = await refreshSettingsSlices(slices);
  if (failures.length) throw new Error(failures.join("；"));
};

/** A slower earlier request must not replace a newer snapshot or health result. */
export const createSettingsReadRegistry = () => {
  const revisions = new Map<string, number>();
  return {
    publish<T>(name: string, value: T, apply: (value: T) => void) {
      revisions.set(name, (revisions.get(name) ?? 0) + 1);
      apply(value);
    },
    async read<T>(name: string, read: () => Promise<T>, apply: (value: T) => void) {
      const revision = (revisions.get(name) ?? 0) + 1;
      revisions.set(name, revision);
      try {
        const value = await read();
        if (revisions.get(name) === revision) apply(value);
      } catch (error) {
        if (revisions.get(name) === revision) throw error;
      }
    },
  };
};
