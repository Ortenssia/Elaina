import { useCallback, useRef, useState } from "react";

const STORAGE_KEY = "elaina.companion.input.v1";
const HISTORY_LIMIT = 50;
interface InputState {
  text: string;
  draft: string;
  history: string[];
  cursor: number | null;
}
const emptyState = (): InputState => ({ text: "", draft: "", history: [], cursor: null });
function readState(): InputState {
  try {
    const value = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "null");
    if (!value || typeof value.text !== "string" || typeof value.draft !== "string"
      || !Array.isArray(value.history) || value.history.length > HISTORY_LIMIT
      || value.history.some((entry: unknown) => typeof entry !== "string")) return emptyState();
    const cursor = value.cursor;
    if (cursor !== null && (!Number.isInteger(cursor) || cursor < 0 || cursor >= value.history.length)) return emptyState();
    return { text: value.text, draft: value.draft, history: value.history, cursor };
  } catch { return emptyState(); }
}

/** UI recall only: drafts and submitted user text never become model memory here. */
export function useCompanionInput() {
  const [state, setState] = useState(readState);
  const latest = useRef(state);
  const sending = useRef(false);
  const update = useCallback((next: InputState) => {
    latest.current = next;
    setState(next);
    // Persist on the action, so closing a WebView cannot beat an effect/debounce.
    try { localStorage.setItem(STORAGE_KEY, JSON.stringify(next)); }
    catch { /* Unavailable storage degrades to this window's in-memory draft. */ }
  }, []);
  const setText = useCallback((text: string) => {
    const current = latest.current;
    update({ ...current, text, draft: current.cursor === null ? text : current.draft });
  }, [update]);
  const recall = useCallback((direction: -1 | 1) => {
    const current = latest.current;
    if (!current.history.length || (current.cursor === null && direction === 1)) return;
    const index = (current.cursor ?? current.history.length) + direction;
    if (index < 0) return;
    if (index >= current.history.length) {
      update({ ...current, text: current.draft, cursor: null });
    } else {
      update({ ...current, draft: current.cursor === null ? current.text : current.draft,
        text: current.history[index], cursor: index });
    }
  }, [update]);
  const submit = useCallback(async (send: (text: string) => Promise<boolean>) => {
    if (sending.current) return false;
    const original = latest.current;
    const text = original.text.trim();
    if (!text) return false;
    sending.current = true;
    try {
      if (!await send(text)) return false;
      const current = latest.current;
      const appended = current.history[current.history.length - 1] === text ? current.history : [...current.history, text];
      const dropped = Math.max(0, appended.length - HISTORY_LIMIT);
      const history = appended.slice(dropped);
      if (current === original) {
        const draft = current.cursor === null ? "" : current.draft;
        update({ text: draft, draft, history, cursor: null });
      } else {
        update({ ...current, history, cursor: current.cursor === null ? null : Math.max(0, current.cursor - dropped) });
      }
      return true;
    } catch { return false; }
    finally { sending.current = false; }
  }, [update]);
  return { inputText: state.text, setInputText: setText, recallInput: recall, submitInput: submit };
}
