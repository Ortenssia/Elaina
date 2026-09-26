export function isComposingKey(event: { isComposing: boolean; keyCode: number }) {
  return event.isComposing || event.keyCode === 229;
}
export function isDismissKey(event: KeyboardEvent) {
  return event.key === "Escape" && !event.repeat && !event.defaultPrevented
    && !isComposingKey(event) && !event.ctrlKey && !event.altKey && !event.metaKey;
}
export function isSummonKey(event: KeyboardEvent) {
  return event.code === "Space" && event.ctrlKey && !event.altKey && !event.shiftKey
    && !event.metaKey && !event.repeat && !event.defaultPrevented && !isComposingKey(event);
}
