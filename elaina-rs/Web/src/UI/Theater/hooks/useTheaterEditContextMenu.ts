import { useEffect, useRef } from "react";
import { dispatchOpenTheaterLightbox } from "../cardGallery";
import { getActiveTheaterSelectionText } from "../theaterMarkdownCore";
import {
  THEATER_SANDBOX_CONTEXTMENU_EVENT,
  type TheaterSandboxContextMenuDetail,
} from "../TheaterHtmlWidget";
import type {
  TheaterContextMenuItem,
  TheaterContextMenuState,
} from "../TheaterInteractionOverlays";

const TEXT_INPUT_TYPES = new Set([
  "",
  "text",
  "search",
  "url",
  "tel",
  "email",
  "password",
  "number",
]);

type TextControl = HTMLInputElement | HTMLTextAreaElement;

function resolveEditableTarget(event: MouseEvent): HTMLElement | null {
  const path = typeof event.composedPath === "function" ? event.composedPath() : [event.target];
  for (const node of path) {
    if (!(node instanceof Element)) continue;
    const el = node.closest<HTMLElement>("input, textarea, [contenteditable]");
    if (!el) continue;
    if (el instanceof HTMLInputElement) {
      return TEXT_INPUT_TYPES.has(el.type.toLowerCase()) ? el : null;
    }
    if (el instanceof HTMLTextAreaElement) return el;
    if (el.isContentEditable) return el;
  }
  return null;
}

function resolveImageTarget(event: MouseEvent): HTMLImageElement | null {
  const path = typeof event.composedPath === "function" ? event.composedPath() : [event.target];
  for (const node of path) {
    if (node instanceof HTMLImageElement) return node;
  }
  return null;
}

function readSelectionRange(el: TextControl): [number, number] | null {
  try {
    const start = el.selectionStart;
    const end = el.selectionEnd;
    return start === null || end === null ? null : [start, end];
  } catch {
    // `number` / `email` inputs throw on selection access.
    return null;
  }
}

async function copyViaHostClipboard(
  text: string,
  label: string,
  showNotice: (msg: string) => void,
): Promise<void> {
  const clean = text.trim();
  if (!clean) return;
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(clean);
    } else {
      const ta = document.createElement("textarea");
      ta.value = clean;
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      document.execCommand("copy");
      document.body.removeChild(ta);
    }
    showNotice(label);
  } catch {
    showNotice("复制失败，请使用 Ctrl+C");
  }
}

/**
 * Unified Theater right-click handler:
 * - Replaces Chromium's native editing menu inside Theater text fields (`藏书阁`, `工坊`, `调优台`, …).
 * - Provides copy / image lightbox menus on read-only selections and images in sub-panels & Shadow DOM.
 * - Suppresses native menus on non-text inputs (checkboxes, sliders) and blank sub-panel surfaces.
 * - Receives `THEATER_SANDBOX_CONTEXTMENU_EVENT` from sandboxed card iframes so card HTML UIs also use
 *   the same themed `TheaterContextMenu` instead of Chromium's default web menu.
 * - Shift + Right-Click always preserves the native browser menu for debugging.
 */
export function useTheaterEditContextMenu(
  setContextMenu: (menu: TheaterContextMenuState | null) => void,
  showNotice: (msg: string) => void,
): void {
  const setMenuRef = useRef(setContextMenu);
  setMenuRef.current = setContextMenu;
  const noticeRef = useRef(showNotice);
  noticeRef.current = showNotice;

  useEffect(() => {
    // Listen on `document` (bubble phase): runs AFTER React's `#root` handlers (so manuscript/card
    // menus take precedence via `event.defaultPrevented`) and BEFORE `window`'s `main.tsx` fallback.
    const onContextMenu = (event: MouseEvent) => {
      if (event.shiftKey || event.defaultPrevented) return;

      const el = resolveEditableTarget(event);
      if (el) {
        event.preventDefault();

        const isTextControl = el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement;
        const control = isTextControl ? (el as TextControl) : null;
        const range = control ? readSelectionRange(control) : null;
        const docSel = window.getSelection();
        const savedRange =
          !control && docSel && docSel.rangeCount > 0 && el.contains(docSel.anchorNode)
            ? docSel.getRangeAt(0).cloneRange()
            : null;
        const selectedText = control
          ? range
            ? control.value.slice(range[0], range[1])
            : ""
          : savedRange
            ? savedRange.toString()
            : "";
        const readOnly = control ? control.readOnly || control.disabled : false;
        const hasSelection = selectedText.length > 0;

        const restore = () => {
          el.focus({ preventScroll: true });
          if (control && range) {
            try {
              control.setSelectionRange(range[0], range[1]);
            } catch {
              // ignore inputs without selection API
            }
          } else if (savedRange) {
            const sel = window.getSelection();
            sel?.removeAllRanges();
            sel?.addRange(savedRange);
          }
        };
        const exec = (command: string, value?: string) => {
          try {
            return document.execCommand(command, false, value);
          } catch {
            return false;
          }
        };

        const items: TheaterContextMenuItem[] = [
          {
            id: "edit_undo",
            label: "撤销",
            shortcut: "Ctrl+Z",
            disabled: readOnly,
            onSelect: () => {
              restore();
              exec("undo");
            },
          },
          {
            id: "edit_redo",
            label: "重做",
            shortcut: "Ctrl+Y",
            disabled: readOnly,
            onSelect: () => {
              restore();
              exec("redo");
            },
          },
          {
            id: "edit_cut",
            label: "剪切",
            shortcut: "Ctrl+X",
            dividerBefore: true,
            disabled: readOnly || !hasSelection,
            onSelect: () => {
              restore();
              if (!exec("cut")) {
                void navigator.clipboard?.writeText(selectedText).then(() => {
                  restore();
                  exec("delete");
                });
              }
            },
          },
          {
            id: "edit_copy",
            label: "复制",
            shortcut: "Ctrl+C",
            disabled: !hasSelection,
            onSelect: () => {
              restore();
              if (!exec("copy")) void navigator.clipboard?.writeText(selectedText);
            },
          },
          {
            id: "edit_paste",
            label: "粘贴",
            shortcut: "Ctrl+V",
            disabled: readOnly,
            onSelect: () => {
              const read = navigator.clipboard?.readText?.();
              if (!read) {
                restore();
                noticeRef.current("当前环境不允许读取剪贴板，请用 Ctrl+V 粘贴");
                return;
              }
              read
                .then((text) => {
                  restore();
                  if (text) exec("insertText", text);
                })
                .catch(() => {
                  restore();
                  noticeRef.current("系统未允许读取剪贴板，请用 Ctrl+V 粘贴");
                });
            },
          },
          {
            id: "edit_select_all",
            label: "全选",
            shortcut: "Ctrl+A",
            dividerBefore: true,
            onSelect: () => {
              el.focus({ preventScroll: true });
              if (control) {
                control.select();
              } else {
                window.getSelection()?.selectAllChildren(el);
              }
            },
          },
        ];

        setMenuRef.current({ x: event.clientX, y: event.clientY, items });
        return;
      }

      // Suppress Chromium's native menu on ALL remaining Theater surfaces (sub-panels, checkboxes, sliders).
      event.preventDefault();

      const sel = window.getSelection();
      const selectedText =
        (sel && !sel.isCollapsed ? sel.toString().trim() : "") ||
        getActiveTheaterSelectionText();
      const img = resolveImageTarget(event);
      const imgSrc = img ? (img.currentSrc || img.src || "").trim() : "";

      const items: TheaterContextMenuItem[] = [];
      if (selectedText) {
        items.push({
          id: "panel_copy_sel",
          label: "复制选中文本",
          shortcut: "Ctrl+C",
          onSelect: () => void copyViaHostClipboard(selectedText, "已复制选中文本", noticeRef.current),
        });
      }
      if (imgSrc) {
        items.push({
          id: "panel_view_img",
          label: "全屏赏阅此图",
          dividerBefore: items.length > 0,
          onSelect: () =>
            dispatchOpenTheaterLightbox({
              src: imgSrc,
              rawUrl: imgSrc,
              title: img?.alt?.trim() || "插图",
            }),
        });
        items.push({
          id: "panel_copy_img_url",
          label: "复制图片链接",
          onSelect: () => void copyViaHostClipboard(imgSrc, "已复制图片链接", noticeRef.current),
        });
      }

      if (items.length > 0) {
        setMenuRef.current({
          x: event.clientX,
          y: event.clientY,
          title: selectedText ? `选区（${selectedText.length} 字）` : img?.alt?.trim() || undefined,
          items,
        });
      } else {
        setMenuRef.current(null);
      }
    };

    const onSandboxContextMenu = (rawEvent: Event) => {
      const detail = (rawEvent as CustomEvent<TheaterSandboxContextMenuDetail>).detail;
      if (!detail) return;
      const items: TheaterContextMenuItem[] = [];

      if (detail.editable) {
        items.push(
          {
            id: "sb_undo",
            label: "撤销",
            shortcut: "Ctrl+Z",
            disabled: detail.readOnly,
            onSelect: () => detail.onEditAction("undo"),
          },
          {
            id: "sb_redo",
            label: "重做",
            shortcut: "Ctrl+Y",
            disabled: detail.readOnly,
            onSelect: () => detail.onEditAction("redo"),
          },
          {
            id: "sb_cut",
            label: "剪切",
            shortcut: "Ctrl+X",
            dividerBefore: true,
            disabled: detail.readOnly || !detail.hasSelection,
            onSelect: () => {
              if (detail.selectedText) {
                void copyViaHostClipboard(detail.selectedText, "已剪切选中文本", noticeRef.current);
              }
              detail.onEditAction("cut");
            },
          },
          {
            id: "sb_copy",
            label: "复制",
            shortcut: "Ctrl+C",
            disabled: !detail.hasSelection,
            onSelect: () => {
              if (detail.selectedText) {
                void copyViaHostClipboard(detail.selectedText, "已复制选中文本", noticeRef.current);
              } else {
                detail.onEditAction("copy");
              }
            },
          },
          {
            id: "sb_paste",
            label: "粘贴",
            shortcut: "Ctrl+V",
            disabled: detail.readOnly,
            onSelect: () => {
              const read = navigator.clipboard?.readText?.();
              if (!read) {
                noticeRef.current("当前环境不允许读取剪贴板，请用 Ctrl+V 粘贴");
                return;
              }
              read
                .then((text) => {
                  if (text) detail.onEditAction("paste", text);
                })
                .catch(() => {
                  noticeRef.current("系统未允许读取剪贴板，请用 Ctrl+V 粘贴");
                });
            },
          },
          {
            id: "sb_select_all",
            label: "全选",
            shortcut: "Ctrl+A",
            dividerBefore: true,
            onSelect: () => detail.onEditAction("selectAll"),
          },
        );
      } else if (detail.selectedText) {
        items.push({
          id: "sb_copy_sel",
          label: "复制选中文本",
          shortcut: "Ctrl+C",
          onSelect: () =>
            void copyViaHostClipboard(detail.selectedText, "已复制选中文本", noticeRef.current),
        });
      }

      if (detail.imageSrc) {
        items.push(
          {
            id: "sb_view_img",
            label: "全屏赏阅此图",
            dividerBefore: items.length > 0,
            onSelect: () =>
              dispatchOpenTheaterLightbox({
                src: detail.imageSrc!,
                rawUrl: detail.imageSrc!,
                title: detail.imageAlt || detail.widgetName || "卡内插图",
              }),
          },
          {
            id: "sb_copy_img",
            label: "复制图片链接",
            onSelect: () =>
              void copyViaHostClipboard(detail.imageSrc!, "已复制图片链接", noticeRef.current),
          },
        );
      }

      if (detail.linkHref && !detail.linkHref.startsWith("javascript:")) {
        items.push({
          id: "sb_copy_link",
          label: "复制链接地址",
          dividerBefore: items.length > 0 && !detail.imageSrc,
          onSelect: () =>
            void copyViaHostClipboard(detail.linkHref!, "已复制链接地址", noticeRef.current),
        });
      }

      items.push({
        id: "sb_reload",
        label: "重新挂载此组件",
        dividerBefore: items.length > 0,
        onSelect: () => detail.onReload(),
      });
      if (detail.onExpand) {
        items.push({
          id: "sb_expand",
          label: "在宽幅视窗中展开",
          onSelect: () => detail.onExpand?.(),
        });
      }
      if (detail.onFallbackToGrimoire) {
        items.push({
          id: "sb_fallback",
          label: "切换为「书卷视图」排版",
          dividerBefore: true,
          onSelect: () => detail.onFallbackToGrimoire?.(),
        });
      }

      setMenuRef.current({
        x: detail.x,
        y: detail.y,
        title: detail.widgetName,
        items,
      });
    };

    document.addEventListener("contextmenu", onContextMenu);
    window.addEventListener(THEATER_SANDBOX_CONTEXTMENU_EVENT, onSandboxContextMenu);
    return () => {
      document.removeEventListener("contextmenu", onContextMenu);
      window.removeEventListener(THEATER_SANDBOX_CONTEXTMENU_EVENT, onSandboxContextMenu);
    };
  }, []);
}
