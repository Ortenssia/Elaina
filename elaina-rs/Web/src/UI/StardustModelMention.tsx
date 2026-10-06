import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { Command } from "cmdk";
import type { ModelRoute } from "../Service/tts";
import type { ModelChoiceGroup } from "../Service/settings/modelRoutePolicy";
import { findStardustMention, insertStardustMention, removeStardustMention, type StardustMention } from "../Service/stardustMention";
import { Button } from "./ui/button";

const MAX_TURN_MODELS = 4;
const key = (provider: string, model: string) => JSON.stringify([provider, model]);

interface Option { value: string; provider: string; model: string; warning?: string; disabled: boolean }

/**
 * `@` model choice from the composer: typing `@` opens a list of models for
 * the next turn, filtered by what follows. Focus stays in the textarea, which
 * passes its keys to `handleKey` first.
 */
export function useStardustModelMention({ textarea, input, setInput, models, groups, disabled, onChange }: {
  textarea: RefObject<HTMLTextAreaElement | null>;
  input: string;
  setInput: (text: string) => void;
  models: ModelRoute[];
  groups: ModelChoiceGroup[];
  disabled: boolean;
  onChange: (models: ModelRoute[]) => void;
}) {
  const [mention, setMention] = useState<StardustMention | null>(null);
  const [active, setActive] = useState("");
  const dismissed = useRef<number | null>(null);
  const composing = useRef(false);
  const caretAfterRender = useRef<number | null>(null);

  const chosen = new Set(models.map((route) => key(route.provider, route.model)));
  const full = models.length >= MAX_TURN_MODELS;
  const query = mention?.query.toLocaleLowerCase() ?? "";
  const options: Option[] = mention ? groups.flatMap((group) => group.models.map((model) => ({
    value: key(group.provider, model.id), provider: group.provider, model: model.id, warning: model.warning,
    disabled: full || chosen.has(key(group.provider, model.id)),
  }))).filter((option) => `${option.model} ${option.provider}`.toLocaleLowerCase().includes(query)) : [];
  const enabled = options.filter((option) => !option.disabled);
  const open = !!mention && !disabled;

  // Keep the highlighted model among the enabled ones as the list changes.
  useEffect(() => {
    if (open && !enabled.some((option) => option.value === active)) setActive(enabled[0]?.value ?? "");
  });
  useLayoutEffect(() => {
    const element = textarea.current, caret = caretAfterRender.current;
    if (element && caret !== null) { caretAfterRender.current = null; element.focus(); element.setSelectionRange(caret, caret); }
  });

  /** Follows the input and caret; called after each edit or caret move. */
  const track = () => {
    const element = textarea.current;
    if (!element || composing.current) return;
    const found = findStardustMention(element.value, element.selectionStart);
    if (found && dismissed.current === found.start) return setMention(null);
    if (!found) dismissed.current = null;
    setMention(found);
  };
  const close = () => { if (mention) dismissed.current = mention.start; setMention(null); };
  const choose = (option: Option) => {
    const element = textarea.current;
    if (!mention || !element || option.disabled) return;
    onChange([...models, { provider: option.provider, model: option.model }]);
    const next = removeStardustMention(input, mention, element.selectionStart);
    caretAfterRender.current = next.caret;
    setInput(next.text);
    setMention(null);
  };
  /** Starts a mention at the caret, as typing `@` would. */
  const start = () => {
    const element = textarea.current;
    if (!element || disabled) return;
    const next = insertStardustMention(input, element.selectionStart ?? input.length);
    dismissed.current = null;
    caretAfterRender.current = next.caret;
    setInput(next.text);
    setMention({ start: next.caret - 1, query: "" });
  };
  /** Handles a key for the open list; returns whether the key was used. */
  const handleKey = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (!open || event.nativeEvent.isComposing) return false;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (!enabled.length) return true;
      const index = enabled.findIndex((option) => option.value === active);
      const step = event.key === "ArrowDown" ? 1 : -1;
      setActive(enabled[(index + step + enabled.length) % enabled.length].value);
      return true;
    }
    if ((event.key === "Enter" && !event.shiftKey) || event.key === "Tab") {
      event.preventDefault();
      const option = enabled.find((candidate) => candidate.value === active);
      if (option) choose(option); else close();
      return true;
    }
    if (event.key === "Escape") { event.preventDefault(); close(); return true; }
    return false;
  };
  const composition = {
    onCompositionStart: () => { composing.current = true; },
    onCompositionEnd: () => { composing.current = false; track(); },
  };
  return { open, mention, options, active, setActive, full, track, close, choose, start, handleKey, composition };
}

export type StardustModelMentionState = ReturnType<typeof useStardustModelMention>;

/** The models of the next turn as removable chips, with the `@` button. */
export function StardustModelChips({ models, disabled, onChange, onMention }: { models: ModelRoute[]; disabled: boolean; onChange: (models: ModelRoute[]) => void; onMention: () => void }) {
  return <div className="mb-2 flex flex-wrap items-center gap-1.5" data-stardust-turn-models>
    {models.map((route, index) => <span key={key(route.provider, route.model) + index} data-stardust-turn-model={key(route.provider, route.model)}
      className="inline-flex h-7 items-center gap-1 rounded-full border border-accent/30 bg-accent-soft/60 pl-2.5 pr-1 text-[11px] text-ink">
      <span className="max-w-48 truncate">{route.model || "未选择模型"}</span><span className="text-ink-subtle">· {route.provider || "—"}</span>
      <button type="button" aria-label={`移除本轮模型 ${route.model}`} disabled={disabled} onClick={() => onChange(models.filter((_, item) => item !== index))}
        className="rounded-full px-1.5 text-ink-muted transition hover:bg-white/10 hover:text-ink disabled:opacity-40">×</button>
    </span>)}
    <Button size="sm" variant="ghost" aria-label="选择本轮模型" disabled={disabled || models.length >= MAX_TURN_MODELS} onClick={onMention}>@ 模型</Button>
    {models.length === 0 && <span className="text-[10px] text-ink-subtle">输入 @ 选择本轮回答的模型</span>}
  </div>;
}

/** The model list of an open mention, shown above the composer. */
export function StardustModelMentionList({ state, id }: { state: StardustModelMentionState; id: string }) {
  const list = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    list.current?.querySelector('[data-selected="true"]')?.scrollIntoView({ block: "nearest" });
  }, [state.active]);
  if (!state.open) return null;
  return <Command id={id} label="本轮模型" shouldFilter={false} value={state.active} onValueChange={state.setActive} loop
    className="absolute bottom-full left-0 z-30 mb-2 w-full max-w-md overflow-hidden rounded-panel border border-line-strong/60 bg-surface/95 shadow-popover backdrop-blur-2xl">
    <div className="border-b border-line px-3 py-2 text-[11px] text-ink-subtle">
      {state.full ? "本轮最多 4 个模型，先移除一个再添加。" : state.mention?.query ? `匹配“${state.mention.query}”的模型` : "选择本轮回答的模型 · ↑↓ 选择，Enter 添加，Esc 关闭"}
    </div>
    <Command.List ref={list} className="max-h-64 overflow-y-auto p-1.5">
      {state.options.length === 0 && <p className="px-3 py-2 text-xs text-ink-subtle">没有匹配的模型。</p>}
      {state.options.map((option) => <Command.Item key={option.value} value={option.value} disabled={option.disabled} onSelect={() => state.choose(option)}
        onMouseDown={(event) => event.preventDefault()} data-stardust-model-option={option.value}
        className="flex cursor-pointer items-center justify-between gap-3 rounded-control px-3 py-1.5 text-xs text-ink-muted data-[selected=true]:bg-white/10 data-[selected=true]:text-ink data-[disabled=true]:cursor-not-allowed data-[disabled=true]:opacity-40">
        <span className="min-w-0 truncate">{option.model} <span className="text-ink-subtle">· {option.provider}</span></span>
        {option.warning && <span className="shrink-0 text-[10px] text-warning">{option.warning}</span>}
      </Command.Item>)}
    </Command.List>
  </Command>;
}
