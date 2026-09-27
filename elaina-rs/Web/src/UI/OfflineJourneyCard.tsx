import { isDismissKey } from "../Service/companionKeys";
import { useEffect, useRef, useState } from "react";
import { journeyScenes, type JourneyPage } from "../Service/lumosHandbook";
import { placeJourney, type JourneyRect } from "../Service/offlineJourneyLayout";
import InteractiveSurface from "../Renderer/InteractiveSurface";
import "./OfflineJourneyCard.css";

interface Props {
  page: JourneyPage;
  /** Unread pages including this one. */
  unreadCount: number;
  mascotRect: JourneyRect;
  viewport: { width: number; height: number };
  onAsk: (scene: string) => Promise<boolean>;
  /** Called once the user has opened and then closed this page. */
  onRead: (id: string) => void;
  onOpenArchive: (id: string) => void;
}

export default function OfflineJourneyCard({ page, unreadCount, mascotRect, viewport, onAsk, onRead, onOpenArchive }: Props) {
  const [open, setOpen] = useState(false);
  const [visited, setVisited] = useState(false);
  const [sceneIndex, setSceneIndex] = useState(0);
  const [asking, setAsking] = useState(false);
  const [notice, setNotice] = useState("");
  const askingRef = useRef(false);
  const reminderRef = useRef<HTMLButtonElement>(null);
  const readerRef = useRef<HTMLElement>(null);
  const scenes = journeyScenes(page);
  const current = scenes[Math.min(sceneIndex, scenes.length - 1)];
  const layout = placeJourney(mascotRect, viewport, open);

  useEffect(() => {
    if (open) readerRef.current?.focus({ preventScroll: true });
  }, [open]);

  const close = () => {
    setOpen(false);
    reminderRef.current?.focus({ preventScroll: true });
    // The page stays in the handbook; reading only clears the reminder.
    if (visited) onRead(page.id);
  };
  const selectScene = (index: number) => {
    setSceneIndex(Math.max(0, Math.min(scenes.length - 1, index)));
    setNotice("");
  };

  if (!current) return null;

  const ask = async () => {
    if (askingRef.current) return;
    askingRef.current = true;
    setAsking(true);
    setNotice("");
    try {
      if (await onAsk(current.text)) close();
      else setNotice("伊蕾娜正忙，稍后再试一次吧。");
    } catch {
      setNotice("这次没能传达，再试一次吧。");
    } finally {
      askingRef.current = false;
      setAsking(false);
    }
  };

  return (
    <InteractiveSurface
      regionId="offline_journey"
      regionSelector=".journey-reminder, .journey-reader"
      role="complementary"
      className="offline-journey"
      aria-label="旅途手记提醒"
      data-no-drag
      style={{ left: layout.left, top: layout.top, width: layout.width, maxHeight: layout.height }}
    >
      <button
        ref={reminderRef}
        className="journey-reminder"
        type="button"
        aria-expanded={open}
        aria-controls="offline-journey-card"
        onClick={() => {
          if (open) close();
          else { setVisited(true); setOpen(true); }
        }}
      >
        <span className="journey-seal" aria-hidden="true">✦</span>
        <span className="journey-reminder-copy">
          <strong>旅途捎来一页手记</strong>
          <span>{open ? "点击收起 · 已收进手记" : visited ? "点击继续翻阅" : `${page.scene_label} · 点击展开`}{unreadCount > 1 && !open ? ` · 还有 ${unreadCount - 1} 页` : ""}</span>
        </span>
        <span aria-hidden="true">{open ? "⌃" : "›"}</span>
      </button>
      {open && (
        <section
          ref={readerRef}
          id="offline-journey-card"
          className="journey-reader"
          tabIndex={-1}
          aria-label="伊蕾娜的旅途手记"
          onKeyDown={(event) => {
            if (isDismissKey(event.nativeEvent)) { event.preventDefault(); event.stopPropagation(); close(); }
            if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
              event.preventDefault();
              event.stopPropagation();
              selectScene(sceneIndex + (event.key === "ArrowLeft" ? -1 : 1));
            }
          }}
        >
          <header className="journey-heading">
            <div><span>灰之魔女 · 旅途片段</span><h2>不在一起的时光</h2></div>
            <button type="button" className="journey-close" aria-label="收起旅途手记" onClick={close}>×</button>
          </header>
          <p className="journey-hint">一段可能的旅途，已收进 Lumos 手记 · 旅途，随时可以再翻开。</p>
          <nav aria-label="旅途片段" className="journey-tabs">
            {scenes.map((scene, index) => (
              <button key={scene.label} type="button" onClick={() => selectScene(index)}
                aria-current={index === sceneIndex ? "step" : undefined}>
                {scene.label}
              </button>
            ))}
          </nav>
          <div className="journey-scene" aria-live="polite">
            <span>{current.label}</span>
            <p>{current.text}</p>
          </div>
          <nav className="journey-paging" aria-label="翻阅手记">
            <button type="button" disabled={sceneIndex === 0} onClick={() => selectScene(sceneIndex - 1)}>← 上一幕</button>
            <span>{sceneIndex + 1} / {scenes.length}</span>
            <button type="button" disabled={sceneIndex === scenes.length - 1} onClick={() => selectScene(sceneIndex + 1)}>下一幕 →</button>
          </nav>
          {notice && <p className="journey-hint" role="status">{notice}</p>}
          <div className="journey-actions">
            <button type="button" className="journey-ask" disabled={asking} onClick={() => { void ask(); }}>
              {asking ? "正在向伊蕾娜提问…" : "聊聊这一幕"}
            </button>
            <button type="button" className="journey-archive" onClick={() => { onRead(page.id); onOpenArchive(page.id); }}>
              在手记中查看全部
            </button>
          </div>
        </section>
      )}
    </InteractiveSurface>
  );
}
