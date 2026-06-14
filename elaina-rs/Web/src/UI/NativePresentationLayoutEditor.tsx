import React, { useCallback, useEffect, useRef, useState } from "react";
import { useRegisterHitRegion } from "../Renderer/HitRegionRegistry";
import type {
  CompanionPresentationLayout,
  PresentationLayoutPatch,
} from "../Service/commandBus";

interface NativePresentationLayoutEditorProps {
  layout: CompanionPresentationLayout;
  saving: boolean;
  onCommitPatch: (patch: PresentationLayoutPatch) => Promise<void>;
}

type DragTarget = "character" | "bubble";

interface DragState {
  target: DragTarget;
  pointerId: number;
  startX: number;
  startY: number;
  offsetX: number;
  offsetY: number;
}

const DEFAULT_CHARACTER = {
  offset_x: 0,
  offset_y: 0,
  scale_permille: 1000,
};

const DEFAULT_BUBBLE = {
  offset_x: 0,
  offset_y: 0,
  max_width: 360,
};

const clamp = (value: number, min: number, max: number) =>
  Math.min(max, Math.max(min, Math.round(value)));

export default function NativePresentationLayoutEditor({
  layout,
  saving,
  onCommitPatch,
}: NativePresentationLayoutEditorProps) {
  const [draft, setDraft] = useState(layout);
  const draftRef = useRef(layout);
  const dragRef = useRef<DragState | null>(null);
  const editorRef = useRef<HTMLDivElement | null>(null);
  const characterRef = useRef<HTMLDivElement | null>(null);
  const bubbleRef = useRef<HTMLDivElement | null>(null);
  const debounceRef = useRef<number | undefined>(undefined);

  useEffect(() => {
    setDraft(layout);
    draftRef.current = layout;
  }, [layout]);

  useEffect(() => () => {
    if (debounceRef.current !== undefined) {
      window.clearTimeout(debounceRef.current);
    }
  }, []);

  const getHitRegions = useCallback(() => {
    return [editorRef.current, characterRef.current, bubbleRef.current]
      .filter((element): element is HTMLDivElement => element !== null)
      .map((element, index) => {
        const rect = element.getBoundingClientRect();
        return {
          id: `native_layout_editor_${index}`,
          bounds: { x: rect.left, y: rect.top, width: rect.width, height: rect.height },
          behavior: "interactive" as const,
        };
      });
  }, []);
  useRegisterHitRegion("native_presentation_layout_editor", true, getHitRegions);

  const commitDraft = useCallback((
    next: CompanionPresentationLayout,
    target: DragTarget | "all",
  ) => {
    if (debounceRef.current !== undefined) {
      window.clearTimeout(debounceRef.current);
      debounceRef.current = undefined;
    }
    const patch: PresentationLayoutPatch = target === "character"
      ? { character: next.character }
      : target === "bubble"
        ? { bubble: next.bubble }
        : { character: next.character, bubble: next.bubble };
    void onCommitPatch(patch);
  }, [onCommitPatch]);

  const scheduleCommit = useCallback((
    next: CompanionPresentationLayout,
    target: DragTarget | "all",
  ) => {
    if (debounceRef.current !== undefined) {
      window.clearTimeout(debounceRef.current);
    }
    debounceRef.current = window.setTimeout(() => {
      debounceRef.current = undefined;
      commitDraft(next, target);
    }, 120);
  }, [commitDraft]);

  const updateDraft = useCallback((
    updater: (current: CompanionPresentationLayout) => CompanionPresentationLayout,
    target: DragTarget | "all",
  ) => {
    setDraft((current) => {
      const next = updater(current);
      draftRef.current = next;
      scheduleCommit(next, target);
      return next;
    });
  }, [scheduleCommit]);

  const startDrag = (target: DragTarget, event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    const source = target === "character" ? draft.character : draft.bubble;
    event.currentTarget.setPointerCapture(event.pointerId);
    dragRef.current = {
      target,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      offsetX: source.offset_x,
      offsetY: source.offset_y,
    };
  };

  const moveDrag = (event: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    event.preventDefault();
    event.stopPropagation();
    const offsetX = clamp(drag.offsetX + event.clientX - drag.startX, -4096, 4096);
    const offsetY = clamp(drag.offsetY + event.clientY - drag.startY, -4096, 4096);
    updateDraft((current) => drag.target === "character"
      ? {
          ...current,
          character: { ...current.character, offset_x: offsetX, offset_y: offsetY },
        }
      : {
          ...current,
          bubble: { ...current.bubble, offset_x: offsetX, offset_y: offsetY },
        }, drag.target);
  };

  const finishDrag = (event: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    event.preventDefault();
    event.stopPropagation();
    event.currentTarget.releasePointerCapture(event.pointerId);
    dragRef.current = null;
    commitDraft(draftRef.current, drag.target);
  };

  const anchorX = draft.window.anchor_x ?? 32;
  const anchorY = draft.window.anchor_y ?? 32;
  const scale = draft.character.scale_permille / 1000;
  const characterWidth = draft.window.width * scale;
  const characterHeight = draft.window.height * scale;
  const characterLeft = anchorX
    + (draft.window.width - characterWidth) / 2
    + draft.character.offset_x;
  const characterTop = anchorY
    + (draft.window.height - characterHeight) / 2
    + draft.character.offset_y;
  const bubbleWidth = Math.min(draft.bubble.max_width, Math.max(160, draft.window.width - 32));
  const bubbleLeft = anchorX
    + draft.window.width
    - bubbleWidth
    - 16
    + draft.bubble.offset_x;
  const bubbleTop = anchorY + 16 + draft.bubble.offset_y;

  return (
    <>
      <div
        className="fixed z-[9950] pointer-events-none border border-cyan-300/55 bg-cyan-400/5 rounded-2xl"
        style={{
          left: anchorX,
          top: anchorY,
          width: draft.window.width,
          height: draft.window.height,
        }}
      >
        <span className="absolute left-3 top-2 rounded bg-slate-950/80 px-2 py-1 text-[10px] font-semibold text-cyan-100">
          Vulkan 窗口 · 可直接拖动人物本体移动窗口
        </span>
      </div>

      <div
        ref={characterRef}
        onPointerDown={(event) => startDrag("character", event)}
        onPointerMove={moveDrag}
        onPointerUp={finishDrag}
        onPointerCancel={finishDrag}
        className="fixed z-[9960] pointer-events-auto cursor-move rounded-[28px] border-2 border-dashed border-purple-300/90 bg-purple-500/10 shadow-[0_0_24px_rgba(168,85,247,0.3)]"
        style={{
          left: characterLeft,
          top: characterTop,
          width: characterWidth,
          height: characterHeight,
        }}
      >
        <span className="absolute left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 whitespace-nowrap rounded-full bg-purple-950/90 px-3 py-1 text-[11px] font-bold text-purple-100">
          拖动真实人物 · {Math.round(scale * 100)}%
        </span>
      </div>

      <div
        ref={bubbleRef}
        onPointerDown={(event) => startDrag("bubble", event)}
        onPointerMove={moveDrag}
        onPointerUp={finishDrag}
        onPointerCancel={finishDrag}
        className="fixed z-[9970] h-[116px] pointer-events-auto cursor-move rounded-2xl border-2 border-dashed border-amber-300/90 bg-amber-300/10 shadow-[0_0_18px_rgba(251,191,36,0.25)]"
        style={{ left: bubbleLeft, top: bubbleTop, width: bubbleWidth }}
      >
        <span className="absolute left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 whitespace-nowrap rounded-full bg-amber-950/90 px-3 py-1 text-[11px] font-bold text-amber-100">
          拖动真实气泡 · {bubbleWidth}px
        </span>
      </div>

      <div
        ref={editorRef}
        className="fixed right-5 top-20 z-[10020] w-[300px] pointer-events-auto rounded-2xl border border-white/15 bg-slate-950/92 p-4 text-white shadow-2xl backdrop-blur-xl"
      >
        <div className="mb-3 flex items-center justify-between">
          <div>
            <div className="text-sm font-bold">原生人物布局</div>
            <div className="text-[10px] text-slate-400">revision {draft.revision}</div>
          </div>
          <span className={`rounded-full px-2 py-1 text-[10px] font-semibold ${
            saving ? "bg-amber-400/20 text-amber-200" : "bg-emerald-400/20 text-emerald-200"
          }`}>
            {saving ? "正在同步" : "已同步"}
          </span>
        </div>

        <label className="mb-3 block text-[11px] text-slate-300">
          人物缩放 {Math.round(scale * 100)}%
          <input
            type="range"
            min={250}
            max={2000}
            step={10}
            value={draft.character.scale_permille}
            onChange={(event) => updateDraft((current) => ({
              ...current,
              character: {
                ...current.character,
                scale_permille: clamp(Number(event.target.value), 250, 3000),
              },
            }), "character")}
            onPointerUp={() => commitDraft(draftRef.current, "character")}
            onBlur={() => commitDraft(draftRef.current, "character")}
            className="mt-1 w-full accent-purple-400"
          />
        </label>

        <label className="mb-3 block text-[11px] text-slate-300">
          气泡最大宽度 {draft.bubble.max_width}px
          <input
            type="range"
            min={160}
            max={1200}
            step={10}
            value={draft.bubble.max_width}
            onChange={(event) => updateDraft((current) => ({
              ...current,
              bubble: {
                ...current.bubble,
                max_width: clamp(Number(event.target.value), 160, 1600),
              },
            }), "bubble")}
            onPointerUp={() => commitDraft(draftRef.current, "bubble")}
            onBlur={() => commitDraft(draftRef.current, "bubble")}
            className="mt-1 w-full accent-amber-300"
          />
        </label>

        <div className="grid grid-cols-2 gap-2 text-[10px] text-slate-400">
          <div>人物 X {draft.character.offset_x}</div>
          <div>人物 Y {draft.character.offset_y}</div>
          <div>气泡 X {draft.bubble.offset_x}</div>
          <div>气泡 Y {draft.bubble.offset_y}</div>
        </div>

        <div className="mt-4 flex gap-2">
          <button
            type="button"
            onClick={() => {
              const next = {
                ...draftRef.current,
                character: { ...DEFAULT_CHARACTER },
                bubble: { ...DEFAULT_BUBBLE },
              };
              setDraft(next);
              draftRef.current = next;
              commitDraft(next, "all");
            }}
            className="flex-1 rounded-lg bg-white/10 px-3 py-2 text-xs font-semibold hover:bg-white/15"
          >
            重置人物与气泡
          </button>
          <button
            type="button"
            onClick={() => commitDraft(draftRef.current, "all")}
            className="flex-1 rounded-lg bg-purple-500 px-3 py-2 text-xs font-bold hover:bg-purple-400"
          >
            立即应用
          </button>
        </div>
      </div>
    </>
  );
}
