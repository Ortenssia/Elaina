import { useCallback, useEffect, useState } from "react";
import { listenObjectEvents, type ObjectEventEnvelope } from "./eventBus";

export interface GeneratedDrawing { id: string; title: string; image_path: string; record_path: string }
const STORAGE_KEY = "elaina.generatedDrawings.v1";
const validDrawing = (value: unknown): value is GeneratedDrawing => {
  if (!value || typeof value !== "object") return false;
  const item = value as GeneratedDrawing;
  return [item.id, item.title, item.image_path, item.record_path].every((field) => typeof field === "string" && field.length > 0);
};
export function drawingFromEvent(event: ObjectEventEnvelope): GeneratedDrawing | null {
  if (event.source !== "capability.generate_image" || event.status !== "finished") return null;
  const payload = event.payload as Record<string, unknown> | undefined;
  return payload?.event === "image_generated" && payload.ok === true && validDrawing(payload) ? payload : null;
}
export function useGeneratedImages() {
  const [drawings, setDrawings] = useState<GeneratedDrawing[]>(() => {
    try {
      const saved: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "[]");
      return Array.isArray(saved) ? saved.filter(validDrawing).slice(-12) : [];
    } catch { return []; }
  });
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    let disposed = false;
    let cleanup: (() => void) | undefined;
    void listenObjectEvents((event) => {
      const drawing = drawingFromEvent(event);
      if (disposed || !drawing) return;
      setDrawings((current) => [...current.filter((item) => item.id !== drawing.id), drawing].slice(-12));
      setVisible(true);
    }).then((unlisten) => { if (disposed) unlisten(); else cleanup = unlisten; })
      .catch((error) => console.warn("Drawing notifications unavailable:", error));
    return () => { disposed = true; cleanup?.(); };
  }, []);
  useEffect(() => {
    try { localStorage.setItem(STORAGE_KEY, JSON.stringify(drawings)); } catch { /* Files remain saved on disk. */ }
  }, [drawings]);
  const dismiss = useCallback(() => setVisible(false), []);
  const show = useCallback(() => setVisible(true), []);
  return { drawings, visible, dismiss, show };
}
