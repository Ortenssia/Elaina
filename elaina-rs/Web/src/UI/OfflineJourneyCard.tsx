import { isDismissKey } from "../Service/companionKeys";
import { useEffect, useRef, useState } from "react";
import type { OfflineTravelBridgeSnapshot } from "../Service/commandBus";
import { placeJourney, type JourneyRect } from "../Service/offlineJourneyLayout";
import InteractiveSurface from "../Renderer/InteractiveSurface";
import "./OfflineJourneyCard.css";

interface Props {
  bridge: OfflineTravelBridgeSnapshot;
  mascotRect: JourneyRect;
  viewport: { width: number; height: number };
  onAsk: (scene: string) => Promise<boolean>;
}

export default function OfflineJourneyCard({ bridge, mascotRect, viewport, onAsk }: Props) {
  const [open, setOpen] = useState(false);
  const [visited, setVisited] = useState(false);
  const [sceneIndex, setSceneIndex] = useState(0);
  const [asking, setAsking] = useState(false);
  const [notice, setNotice] = useState("");
  const askingRef = useRef(false);
  const reminderRef = useRef<HTMLButtonElement>(null);
  const readerRef = useRef<HTMLElement>(null);
  const story = bridge.story;
  const scenes = story ? [
    { label: "缘起", text: story.premise },
    ...story.beats.map((text, index) => ({ label: `第${index + 1}幕`, text })),
    { label: "余韵", text: story.lingering_thought },
  ] : [];
  const current = scenes[Math.min(sceneIndex, scenes.length - 1)];
  const layout = placeJourney(mascotRect, viewport, open);

  useEffect(() => {
    if (open) readerRef.current?.focus({ preventScroll: true });
  }, [open]);

  const close = () => {
    setOpen(false);
    reminderRef.current?.focus({ preventScroll: true });
  };
  const selectScene = (index: number) => {
    setSceneIndex(Math.max(0, Math.min(scenes.length - 1, index)));
    setNotice("");
  };

  if (!story || !current) return null;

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
          <span>{open ? "点击收起" : visited ? "点击继续翻阅" : "有一段新见闻 · 点击展开"}</span>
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
          <p className="journey-hint">一段可能的旅途，留待你慢慢翻阅。</p>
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
          <button type="button" className="journey-ask" disabled={asking} onClick={() => { void ask(); }}>
            {asking ? "正在向伊蕾娜提问…" : "聊聊这一幕"}
          </button>
        </section>
      )}
    </InteractiveSurface>
  );
}
