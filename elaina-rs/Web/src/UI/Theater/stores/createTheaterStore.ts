import type React from "react";
import { useCallback, useRef, useSyncExternalStore } from "react";

export function shallowEqual<T>(a: T, b: T): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== "object" || a === null || typeof b !== "object" || b === null) {
    return false;
  }
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false;
    for (let i = 0; i < a.length; i += 1) {
      if (!Object.is(a[i], b[i])) return false;
    }
    return true;
  }
  const keysA = Object.keys(a as Record<string, unknown>);
  const keysB = Object.keys(b as Record<string, unknown>);
  if (keysA.length !== keysB.length) return false;
  const recA = a as Record<string, unknown>;
  const recB = b as Record<string, unknown>;
  for (const key of keysA) {
    if (!Object.prototype.hasOwnProperty.call(recB, key) || !Object.is(recA[key], recB[key])) {
      return false;
    }
  }
  return true;
}

export type TheaterStoreUpdater<S extends object> =
  | Partial<S>
  | ((prev: S) => Partial<S> | S);

export interface TheaterExternalStore<S extends object> {
  getState: () => S;
  setState: (updater: TheaterStoreUpdater<S>) => void;
  reset: () => void;
  subscribe: (listener: () => void) => () => void;
}

/**
 * Lightweight domain-scoped external store factory backed by React 18 `useSyncExternalStore`.
 * Performs key-level `Object.is` diffing before notifying listeners so no-op updates emit zero re-renders.
 */
export function createTheaterStore<S extends object>(
  createInitialState: () => S,
): TheaterExternalStore<S> {
  let state: S = createInitialState();
  const listeners = new Set<() => void>();

  const emit = () => {
    for (const listener of listeners) {
      try {
        listener();
      } catch {
        // isolate subscriber errors
      }
    }
  };

  return {
    getState: () => state,

    setState: (updater) => {
      const patch = typeof updater === "function" ? updater(state) : updater;
      if (!patch || patch === state) return;
      let changed = false;
      const patchRec = patch as Record<string, unknown>;
      const stateRec = state as Record<string, unknown>;
      for (const key of Object.keys(patchRec)) {
        if (!Object.is(stateRec[key], patchRec[key])) {
          changed = true;
          break;
        }
      }
      if (!changed) return;
      state = { ...state, ...patch };
      emit();
    },

    reset: () => {
      const fresh = createInitialState();
      if (shallowEqual(state, fresh)) return;
      state = fresh;
      emit();
    },

    subscribe: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}

/**
 * Creates a fine-grained selector hook bound to a specific domain store.
 * Subscribers re-render ONLY when `equalityFn(prevSelected, nextSelected)` returns false.
 */
export function createTheaterStoreHook<S extends object>(store: TheaterExternalStore<S>) {
  return function useTheaterStoreSelector<T>(
    selector: (state: S) => T,
    equalityFn: (a: T, b: T) => boolean = Object.is,
  ): T {
    const selectorRef = useRef(selector);
    selectorRef.current = selector;
    const equalityRef = useRef(equalityFn);
    equalityRef.current = equalityFn;
    const cacheRef = useRef<{ initialized: boolean; value: T }>({
      initialized: false,
      value: undefined as unknown as T,
    });

    const getSnapshot = useCallback((): T => {
      const next = selectorRef.current(store.getState());
      if (cacheRef.current.initialized && equalityRef.current(cacheRef.current.value, next)) {
        return cacheRef.current.value;
      }
      cacheRef.current = { initialized: true, value: next };
      return next;
    }, []);

    return useSyncExternalStore(store.subscribe, getSnapshot, getSnapshot);
  };
}

/**
 * Produces a module-stable `React.Dispatch<React.SetStateAction<S[K]>>` setter for a single store field.
 */
export function makeStoreFieldSetter<S extends object, K extends keyof S>(
  store: TheaterExternalStore<S>,
  key: K,
): React.Dispatch<React.SetStateAction<S[K]>> {
  return (action: React.SetStateAction<S[K]>) => {
    store.setState((prev) => {
      const current = prev[key];
      const next =
        typeof action === "function"
          ? (action as (value: S[K]) => S[K])(current)
          : action;
      if (Object.is(current, next)) return prev;
      return { [key]: next } as unknown as Partial<S>;
    });
  };
}
