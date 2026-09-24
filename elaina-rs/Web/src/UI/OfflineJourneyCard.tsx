import { useEffect, useState } from "react";
import type { OfflineTravelBridgeSnapshot } from "../Service/commandBus";

interface Props {
  bridge: OfflineTravelBridgeSnapshot;
  open: boolean;
  onClose: () => void;
  onOpen: () => void;
  onAsk: (scene: string) => Promise<boolean>;
}

export default function OfflineJourneyCard({ bridge, open, onClose, onOpen, onAsk }: Props) {
  const [sceneIndex, setSceneIndex] = useState(0);
  const [asking, setAsking] = useState(false);
  const story = bridge.story;
  const scenes = story ? [
    { label: "缘起", text: story.premise },
    ...story.beats.map((text, index) => ({ label: `第${index + 1}幕`, text })),
    { label: "余韵", text: story.lingering_thought },
  ] : [];
  const current = scenes[Math.min(sceneIndex, scenes.length - 1)];

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
      if (event.key === "ArrowLeft") setSceneIndex((index) => Math.max(0, index - 1));
      if (event.key === "ArrowRight") setSceneIndex((index) => Math.min(scenes.length - 1, index + 1));
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose, scenes.length]);

  if (!story || !current) return null;

  const ask = async () => {
    if (asking) return;
    setAsking(true);
    try {
      if (await onAsk(current.text)) onClose();
    } finally {
      setAsking(false);
    }
  };

  return (
    <div className="pointer-events-auto" style={{ position: "fixed", zIndex: 7000, top: 76, right: 24 }}>
      <button
        type="button"
        onClick={open ? onClose : onOpen}
        aria-expanded={open}
        aria-controls="offline-journey-card"
        style={{
          display: "block", marginLeft: "auto", padding: "9px 15px", borderRadius: 999,
          border: "1px solid rgba(221,191,132,.75)", background: "rgba(34,25,51,.92)",
          color: "#f4dfad", fontSize: 13, cursor: "pointer", boxShadow: "0 8px 26px rgba(0,0,0,.3)",
        }}
      >
        ✦ {open ? "合上旅途手记" : "翻开旅途手记"}
      </button>
      {open && (
        <section
          id="offline-journey-card"
          role="dialog"
          aria-label="伊蕾娜的旅途手记"
          style={{
            width: "min(420px, calc(100vw - 48px))", maxHeight: "min(75vh, 650px)",
            overflowY: "auto", boxSizing: "border-box", marginTop: 10, padding: 22,
            borderRadius: 20, border: "1px solid rgba(211,181,237,.48)",
            background: "linear-gradient(150deg, rgba(38,27,61,.97), rgba(19,18,37,.97))",
            color: "#f0e7f6", boxShadow: "0 22px 60px rgba(0,0,0,.48)",
          }}
        >
          <div style={{ color: "#d8b878", fontSize: 12, letterSpacing: ".18em" }}>灰之魔女 · 旅途片段</div>
          <h2 style={{ fontFamily: "serif", fontSize: 24, margin: "8px 0 5px" }}>不在一起的时光</h2>
          <p style={{ fontSize: 12, color: "#b9aaca", margin: "0 0 18px" }}>
            这是一段可能的旅途。你可以翻阅，也可以问问伊蕾娜。
          </p>
          <nav aria-label="旅途片段" style={{ display: "flex", flexWrap: "wrap", gap: 7, marginBottom: 18 }}>
            {scenes.map((scene, index) => (
              <button
                key={scene.label}
                type="button"
                onClick={() => setSceneIndex(index)}
                aria-current={index === sceneIndex ? "step" : undefined}
                style={{
                  padding: "6px 10px", borderRadius: 8, cursor: "pointer", fontSize: 12,
                  border: index === sceneIndex ? "1px solid #d8b878" : "1px solid rgba(204,179,229,.3)",
                  background: index === sceneIndex ? "rgba(216,184,120,.18)" : "rgba(255,255,255,.04)",
                  color: index === sceneIndex ? "#f6dfa9" : "#d3c5df",
                }}
              >
                {scene.label}
              </button>
            ))}
          </nav>
          <div style={{ minHeight: 125, padding: "16px 18px", borderRadius: 14, background: "rgba(217,192,244,.08)" }}>
            <div style={{ fontSize: 12, color: "#d8b878", marginBottom: 10 }}>{current.label}</div>
            <p style={{ margin: 0, lineHeight: 1.8, fontSize: 15, whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
              {current.text}
            </p>
          </div>
          <div style={{ display: "flex", justifyContent: "space-between", gap: 10, marginTop: 17 }}>
            <button type="button" disabled={sceneIndex === 0} onClick={() => setSceneIndex(sceneIndex - 1)}
              style={{ color: "#d9cae8", background: "transparent", border: 0, padding: 6, opacity: sceneIndex === 0 ? .45 : 1, cursor: "pointer" }}>← 上一幕</button>
            <span style={{ fontSize: 12, color: "#a99abb" }}>{sceneIndex + 1} / {scenes.length}</span>
            <button type="button" disabled={sceneIndex === scenes.length - 1} onClick={() => setSceneIndex(sceneIndex + 1)}
              style={{ color: "#d9cae8", background: "transparent", border: 0, padding: 6, opacity: sceneIndex === scenes.length - 1 ? .45 : 1, cursor: "pointer" }}>下一幕 →</button>
          </div>
          <button
            type="button"
            disabled={asking}
            onClick={() => { void ask(); }}
            style={{
              width: "100%", marginTop: 19, padding: "11px 14px", borderRadius: 11,
              background: "linear-gradient(90deg, #7456aa, #9675c5)", color: "white",
              fontSize: 14, fontWeight: 600, cursor: asking ? "wait" : "pointer",
            }}
          >
            {asking ? "正在向伊蕾娜提问…" : "问问伊蕾娜这一幕"}
          </button>
        </section>
      )}
    </div>
  );
}
