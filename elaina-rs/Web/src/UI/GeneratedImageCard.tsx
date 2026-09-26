import { useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import InteractiveSurface from "../Renderer/InteractiveSurface";
import { isDismissKey } from "../Service/companionKeys";
import { placeJourney, type JourneyRect } from "../Service/offlineJourneyLayout";
import type { GeneratedDrawing } from "../Service/useGeneratedImages";
import "./OfflineJourneyCard.css";
import "./GeneratedImageCard.css";

interface Props {
  drawings: GeneratedDrawing[];
  mascotRect: JourneyRect;
  viewport: { width: number; height: number };
  onDismiss: () => void;
}
export default function GeneratedImageCard({ drawings, mascotRect, viewport, onDismiss }: Props) {
  const [open, setOpen] = useState(false);
  const [selected, setSelected] = useState(drawings.length - 1);
  const [failed, setFailed] = useState(false);
  const reminder = useRef<HTMLButtonElement>(null);
  const reader = useRef<HTMLElement>(null);
  const latestId = drawings[drawings.length - 1]?.id;
  useEffect(() => { setSelected(drawings.length - 1); }, [latestId, drawings.length]);
  const drawing = drawings[Math.min(selected, drawings.length - 1)];
  useEffect(() => { setFailed(false); }, [drawing?.id]);
  useEffect(() => { if (open) reader.current?.focus({ preventScroll: true }); }, [open]);
  const close = () => { setOpen(false); reminder.current?.focus({ preventScroll: true }); };
  const layout = placeJourney(mascotRect, viewport, open);
  if (!drawing) return null;
  return <InteractiveSurface regionId="generated_drawing" regionSelector=".journey-reminder, .journey-reader"
    role="complementary" aria-label="伊蕾娜的画作" className="offline-journey generated-drawing" data-no-drag
    style={{ left: layout.left, top: layout.top, width: layout.width, maxHeight: layout.height }}
    onKeyDown={(event) => {
      if (isDismissKey(event.nativeEvent)) { event.preventDefault(); event.stopPropagation(); if (open) close(); else onDismiss(); }
    }}>
    <button ref={reminder} type="button" className="journey-reminder" aria-expanded={open} aria-controls="drawing-reader"
      onClick={() => open ? close() : setOpen(true)}>
      <span className="journey-seal" aria-hidden="true">✧</span>
      <span className="journey-reminder-copy"><strong>伊蕾娜画好了一张画</strong><span>{open ? "点击收起" : "点击查看画作"}</span></span>
    </button>
    {open && <section ref={reader} id="drawing-reader" className="journey-reader" tabIndex={-1} aria-label="画作预览">
      <div className="journey-heading"><h2>{drawing.title}</h2><button type="button" className="journey-close" aria-label="收起画作" onClick={close}>×</button></div>
      {failed ? <p className="journey-hint">图片暂时无法显示，可从下方保存位置查看。</p> :
        <img className="drawing-image" src={convertFileSrc(drawing.image_path)} alt={drawing.title} onError={() => setFailed(true)} />}
      <p className="drawing-location">已保存：{drawing.image_path}</p>
      {drawings.length > 1 && <nav className="journey-paging" aria-label="切换画作">
        <button type="button" disabled={selected <= 0} onClick={() => setSelected((i) => i - 1)}>上一张</button>
        <span>{selected + 1} / {drawings.length}</span>
        <button type="button" disabled={selected >= drawings.length - 1} onClick={() => setSelected((i) => i + 1)}>下一张</button>
      </nav>}
      <button type="button" className="journey-ask" onClick={onDismiss}>收好画作</button>
    </section>}
  </InteractiveSurface>;
}
