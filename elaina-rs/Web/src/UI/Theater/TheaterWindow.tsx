import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { commandBus } from "../../Service/commandBus";
import {
  fileToBase64,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterSession,
  type TheaterSessionSummary,
  type TheaterStageBeat,
} from "../../Service/theaterApi";

const EMOTION_BADGE: Record<string, { label: string; color: string }> = {
  gentle: { label: "温柔", color: "text-[#9A5B25] border-[#D99B52]/35 bg-[#FBF2E4]" },
  happy: { label: "开心", color: "text-[#8A611C] border-[#D9B152]/35 bg-[#FBF6E2]" },
  surprised: { label: "惊讶", color: "text-[#2A6482] border-[#6FA8C4]/35 bg-[#EBF5FA]" },
  shy: { label: "害羞", color: "text-[#A84452] border-[#DA8692]/35 bg-[#FBEFF1]" },
  sad: { label: "低落", color: "text-[#4D5A82] border-[#8E9BC0]/35 bg-[#EEF1F8]" },
  angry: { label: "生气", color: "text-[#A63A3A] border-[#D97878]/35 bg-[#FBECEC]" },
  teasing: { label: "打趣", color: "text-[#8C456B] border-[#C985A8]/35 bg-[#F9EDF4]" },
  calm: { label: "平静", color: "text-[#635D55] border-[#23201D]/12 bg-[#F2EDE4]" },
};

/** Warm editorial illustrated-book watercolor washes instead of heavy dark purple. */
function backdropWashForMood(lighting?: string | null, bgmMood?: string | null): string {
  const key = `${lighting ?? ""} ${bgmMood ?? ""}`.toLowerCase();
  if (key.includes("rain") || key.includes("night") || key.includes("moon")) {
    return "radial-gradient(circle at 50% 24%, #E6EBF2 0%, #ECE8DF 55%, #DFD9CE 100%)";
  }
  if (key.includes("warm") || key.includes("fire") || key.includes("sunset") || key.includes("dusk")) {
    return "radial-gradient(circle at 50% 24%, #F7E8D8 0%, #F5EFE6 56%, #E8DFD2 100%)";
  }
  if (key.includes("forest") || key.includes("morning")) {
    return "radial-gradient(circle at 50% 24%, #E6EFE9 0%, #F2EFE8 58%, #E3DFD4 100%)";
  }
  return "radial-gradient(circle at 50% 24%, #FAF6EE 0%, #F3EEE5 58%, #E7E0D3 100%)";
}

function cameraTransformClass(camera?: string | null): string {
  switch (camera) {
    case "close_up":
      return "scale-[1.07] translate-y-2";
    case "wide":
      return "scale-[0.95] -translate-y-1";
    case "shake":
      return "scale-[1.02]";
    case "focus_speaker":
    default:
      return "scale-100 translate-y-0";
  }
}

export default function TheaterWindow() {
  const [cards, setCards] = useState<TheaterCharacterCard[]>([]);
  const [sessions, setSessions] = useState<TheaterSessionSummary[]>([]);
  const [activeSession, setActiveSession] = useState<TheaterSession | null>(null);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [backlogOpen, setBacklogOpen] = useState(false);
  const [cgOverlayPath, setCgOverlayPath] = useState<string | null>(null);

  const [beatIndex, setBeatIndex] = useState(0);
  const [typedLen, setTypedLen] = useState(0);
  const [autoPlay, setAutoPlay] = useState(false);
  const [voiceOn, setVoiceOn] = useState(true);

  const [inputText, setInputText] = useState("");
  const [sending, setSending] = useState(false);
  const [cgGenerating, setCgGenerating] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [dragOver, setDragOver] = useState(false);

  const audioRef = useRef<HTMLAudioElement | null>(null);
  const prefetchCacheRef = useRef<Map<string, Promise<string | null>>>(new Map());
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const showNotice = useCallback((msg: string) => {
    setNotice(msg);
    window.setTimeout(() => {
      setNotice((prev) => (prev === msg ? null : prev));
    }, 3600);
  }, []);

  const loadState = useCallback(async (selectSessionId?: string) => {
    try {
      const state = await theaterApi.getState();
      setCards(state.cards);
      setSessions(state.sessions);
      const targetId = selectSessionId ?? state.sessions[0]?.id;
      if (targetId) {
        const loaded = await theaterApi.getSession(targetId);
        setActiveSession(loaded);
        setBeatIndex(0);
      } else if (state.cards.length > 0) {
        const created = await theaterApi.createSession(state.cards[0].id);
        setActiveSession(created);
        setBeatIndex(0);
        const refreshed = await theaterApi.getState();
        setSessions(refreshed.sessions);
      }
    } catch (err) {
      showNotice(`冒险谭载入失败：${String(err)}`);
    }
  }, [showNotice]);

  useEffect(() => {
    void loadState();
  }, [loadState]);

  const activeCard = useMemo(
    () => cards.find((c) => c.id === activeSession?.cardId) ?? cards[0] ?? null,
    [cards, activeSession?.cardId],
  );

  const latestStageTurn = useMemo(() => {
    if (!activeSession) return null;
    for (let i = activeSession.turns.length - 1; i >= 0; i--) {
      if (activeSession.turns[i].role === "stage" && activeSession.turns[i].beats.length > 0) {
        return activeSession.turns[i];
      }
    }
    return null;
  }, [activeSession]);

  const currentBeats = latestStageTurn?.beats ?? [];
  const currentBeat: TheaterStageBeat | null =
    currentBeats[Math.min(beatIndex, Math.max(0, currentBeats.length - 1))] ?? null;

  useEffect(() => {
    if (!currentBeat) {
      setTypedLen(0);
      return;
    }
    setTypedLen(0);
    const total = currentBeat.displayText.length;
    if (total === 0) return;
    const timer = window.setInterval(() => {
      setTypedLen((prev) => {
        if (prev >= total) {
          window.clearInterval(timer);
          return total;
        }
        return prev + 2;
      });
    }, 24);
    return () => window.clearInterval(timer);
  }, [currentBeat?.sequence, currentBeat?.displayText, latestStageTurn?.id]);

  const synthesizeBeat = useCallback((beat: TheaterStageBeat): Promise<string | null> => {
    const text = beat.speechText?.trim();
    if (!text) return Promise.resolve(null);
    const key = `${beat.speakerId}|${beat.speechLanguage}|${text}`;
    const existing = prefetchCacheRef.current.get(key);
    if (existing) return existing;
    const job = commandBus
      .prepareCachedSpeech(text, beat.emotion, beat.speechLanguage || "ja")
      .then((res) => (res && typeof res.wav_path === "string" ? res.wav_path : null))
      .catch(() => null);
    prefetchCacheRef.current.set(key, job);
    return job;
  }, []);

  useEffect(() => {
    if (!voiceOn || !currentBeat) {
      audioRef.current?.pause();
      return;
    }
    let cancelled = false;
    const nextBeat = currentBeats[beatIndex + 1];
    if (nextBeat && nextBeat.speechText?.trim()) {
      void synthesizeBeat(nextBeat);
    }

    if (!currentBeat.speechText?.trim()) return;
    void synthesizeBeat(currentBeat).then((wavPath) => {
      if (cancelled || !wavPath) return;
      try {
        audioRef.current?.pause();
        const audio = new Audio(convertFileSrc(wavPath));
        audioRef.current = audio;
        void audio.play().catch(() => {});
      } catch {
        // Ignore audio device errors silently
      }
    });
    return () => {
      cancelled = true;
    };
  }, [voiceOn, currentBeat, beatIndex, currentBeats, synthesizeBeat]);

  const advanceBeat = useCallback(() => {
    if (!currentBeat) return;
    if (typedLen < currentBeat.displayText.length) {
      setTypedLen(currentBeat.displayText.length);
      return;
    }
    if (beatIndex < currentBeats.length - 1) {
      setBeatIndex((i) => i + 1);
    }
  }, [currentBeat, typedLen, beatIndex, currentBeats.length]);

  useEffect(() => {
    if (!autoPlay || !currentBeat) return;
    if (typedLen < currentBeat.displayText.length) return;
    if (beatIndex >= currentBeats.length - 1) return;
    const wait = Math.max(1200, currentBeat.pauseAfterMs + 1400);
    const timer = window.setTimeout(() => setBeatIndex((i) => i + 1), wait);
    return () => window.clearTimeout(timer);
  }, [autoPlay, currentBeat, typedLen, beatIndex, currentBeats.length]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) return;
      if (e.code === "Space") {
        e.preventDefault();
        advanceBeat();
      } else if (e.key === "Escape") {
        if (cgOverlayPath) setCgOverlayPath(null);
        else if (backlogOpen) setBacklogOpen(false);
        else if (drawerOpen) setDrawerOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [advanceBeat, cgOverlayPath, backlogOpen, drawerOpen]);

  const handleSend = useCallback(async (textOverride?: string) => {
    if (!activeSession || sending) return;
    const content = (textOverride ?? inputText).trim();
    if (!content) return;
    setSending(true);
    setInputText("");
    try {
      const res = await theaterApi.sendTurn(activeSession.id, content);
      setActiveSession(res.session);
      setBeatIndex(0);
      const refreshed = await theaterApi.getState();
      setSessions(refreshed.sessions);
      if (res.loreMatched > 0) {
        showNotice(`世界书命中 ${res.loreMatched} 条设定`);
      }
    } catch (err) {
      showNotice(`推进篇章失败：${String(err)}`);
    } finally {
      setSending(false);
    }
  }, [activeSession, sending, inputText, showNotice]);

  const handleImportFiles = useCallback(async (files: FileList | null) => {
    if (!files || files.length === 0) return;
    const file = files[0];
    try {
      const b64 = await fileToBase64(file);
      const card = await theaterApi.importCard(b64);
      const session = await theaterApi.createSession(card.id);
      const state = await theaterApi.getState();
      setCards(state.cards);
      setSessions(state.sessions);
      setActiveSession(session);
      setBeatIndex(0);
      setDrawerOpen(false);
      showNotice(`已导入角色卡「${card.name}」（默认记忆隔离）`);
    } catch (err) {
      showNotice(`角色卡导入失败：${String(err)}`);
    }
  }, [showNotice]);

  const handleToggleMemoryScope = useCallback(async () => {
    if (!activeSession) return;
    const nextScope =
      activeSession.memoryScope === "isolated" ? "companion_shared" : "isolated";
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, {
        memoryScope: nextScope,
      });
      setActiveSession(updated);
      showNotice(
        nextScope === "companion_shared"
          ? "已切换为与主伴侣共享记忆（仅读取；回流需单独开启）"
          : "已切换为严格记忆隔离",
      );
    } catch (err) {
      showNotice(String(err));
    }
  }, [activeSession, showNotice]);

  const handleToggleFlowback = useCallback(async () => {
    if (!activeSession) return;
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, {
        flowbackOptIn: !activeSession.flowbackOptIn,
      });
      setActiveSession(updated);
      showNotice(
        updated.flowbackOptIn ? "已开启篇章记忆回流至主伴侣" : "已关闭篇章记忆回流",
      );
    } catch (err) {
      showNotice(String(err));
    }
  }, [activeSession, showNotice]);

  const handleRewind = useCallback(async (keepTurns: number) => {
    if (!activeSession) return;
    try {
      const updated = await theaterApi.rewind(activeSession.id, keepTurns);
      setActiveSession(updated);
      setBeatIndex(0);
      setBacklogOpen(false);
      showNotice(`已回溯至第 ${keepTurns} 幕节点`);
    } catch (err) {
      showNotice(`回溯失败：${String(err)}`);
    }
  }, [activeSession, showNotice]);

  const handleGenerateCg = useCallback(async () => {
    if (!activeSession || !latestStageTurn || cgGenerating) return;
    setCgGenerating(true);
    try {
      const res = await theaterApi.generateCg(activeSession.id, latestStageTurn.id);
      if (res.imagePath) {
        setCgOverlayPath(res.imagePath);
        const reloaded = await theaterApi.getSession(activeSession.id);
        setActiveSession(reloaded);
        showNotice(res.status === "cache_hit" ? "已加载缓存插画" : "已绘就这一刻的插画");
      } else {
        showNotice(res.detail ?? "请先在设置中配置生图模型以绘制插画");
      }
    } catch (err) {
      showNotice(`插画绘制失败：${String(err)}`);
    } finally {
      setCgGenerating(false);
    }
  }, [activeSession, latestStageTurn, cgGenerating, showNotice]);

  const handleCloseWindow = useCallback(() => {
    audioRef.current?.pause();
    void getCurrentWebviewWindow().destroy();
  }, []);

  const backgroundSrc = activeSession?.currentBackgroundPath
    ? convertFileSrc(activeSession.currentBackgroundPath)
    : null;
  const avatarSrc = activeCard?.avatarPath ? convertFileSrc(activeCard.avatarPath) : null;
  const emotionMeta =
    EMOTION_BADGE[currentBeat?.emotion?.toLowerCase() ?? "calm"] ?? EMOTION_BADGE.calm;

  return (
    <div
      className="relative w-full h-full overflow-hidden select-none bg-[#F5F1EA] text-[#23201D] flex flex-col font-sans"
      onDragOver={(e) => {
        e.preventDefault();
        setDragOver(true);
      }}
      onDragLeave={() => setDragOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setDragOver(false);
        void handleImportFiles(e.dataTransfer.files);
      }}
    >
      {/* Layer 1: Warm Illustrated Book Wash or Cached Scene Backdrop */}
      <div
        className="absolute inset-0 transition-all duration-1000"
        style={{
          background: backdropWashForMood(
            activeSession?.currentLighting,
            activeSession?.currentBgmMood,
          ),
        }}
      />
      {backgroundSrc && (
        <>
          <img
            src={backgroundSrc}
            alt="Scene Backdrop"
            className="absolute inset-0 w-full h-full object-cover transition-opacity duration-1000"
          />
          <div className="absolute inset-0 bg-gradient-to-t from-[#FAF8F4]/92 via-[#FAF8F4]/18 to-[#FAF8F4]/55 pointer-events-none" />
        </>
      )}

      {/* Top Claude-Style Editorial Header */}
      <header
        data-tauri-drag-region
        className="relative z-30 flex items-center justify-between px-5 py-2.5 border-b border-[#23201D]/10 bg-[#FAF8F4]/90 backdrop-blur-xl"
      >
        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={() => setDrawerOpen((v) => !v)}
            className="px-3 py-1.5 rounded-lg bg-[#F2EDE4] hover:bg-[#EAE3D7] border border-[#23201D]/10 text-xs font-medium text-[#23201D] transition-colors"
          >
            篇章目录 ({sessions.length})
          </button>
          <div className="flex items-baseline gap-2.5">
            <h1 className="font-serif text-[15px] font-semibold tracking-wide text-[#23201D]">
              妮可冒险谭
            </h1>
            <span className="text-xs text-[#7A7268]">
              {activeSession?.title ?? "旅途新篇"}
            </span>
          </div>
        </div>

        <div className="flex items-center gap-2">
          {activeSession && (
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={handleToggleMemoryScope}
                className={`px-2.5 py-1 rounded-full text-[11px] font-medium border transition-colors ${
                  activeSession.memoryScope === "companion_shared"
                    ? "bg-[#C96442]/10 border-[#C96442]/30 text-[#A8492A]"
                    : "bg-[#2F7D57]/10 border-[#2F7D57]/25 text-[#246344]"
                }`}
                title="点击切换记忆防火墙策略（外部角色卡强制隔离）"
              >
                {activeSession.memoryScope === "companion_shared"
                  ? "与伴侣共享记忆"
                  : "记忆隔离中"}
              </button>
              {activeSession.memoryScope === "companion_shared" && (
                <button
                  type="button"
                  onClick={handleToggleFlowback}
                  className={`px-2 py-1 rounded-full text-[11px] font-medium border transition-colors ${
                    activeSession.flowbackOptIn
                      ? "bg-[#23201D] border-[#23201D] text-[#FAF8F4]"
                      : "bg-[#F2EDE4] border-[#23201D]/10 text-[#6F685F]"
                  }`}
                  title="是否允许本篇章剧情回流到主伴侣长期记忆"
                >
                  {activeSession.flowbackOptIn ? "回流已开" : "回流关闭"}
                </button>
              )}
            </div>
          )}

          <button
            type="button"
            onClick={() => setBacklogOpen((v) => !v)}
            className="px-2.5 py-1 rounded-lg bg-[#F2EDE4] hover:bg-[#EAE3D7] border border-[#23201D]/10 text-xs font-medium text-[#4A443E]"
          >
            回溯
          </button>
          <button
            type="button"
            onClick={handleCloseWindow}
            className="w-7 h-7 rounded-full hover:bg-[#23201D]/8 text-[#6F685F] hover:text-[#23201D] flex items-center justify-center text-xs transition-colors"
            title="关闭妮可冒险谭"
          >
            ✕
          </button>
        </div>
      </header>

      {/* Editorial Toast Notice */}
      {notice && (
        <div className="absolute top-14 left-1/2 -translate-x-1/2 z-50 px-4 py-1.5 rounded-full bg-[#23201D] text-xs font-medium text-[#FAF8F4] shadow-lg">
          {notice}
        </div>
      )}

      {/* Drag-and-Drop Overlay for SillyTavern Chara Card v2 */}
      {dragOver && (
        <div className="absolute inset-0 z-50 bg-[#FAF8F4]/92 backdrop-blur-md border-2 border-dashed border-[#C96442] m-4 rounded-3xl flex flex-col items-center justify-center gap-2">
          <div className="font-serif text-lg font-semibold text-[#23201D]">
            松开即可导入 SillyTavern 角色卡 (PNG / JSON)
          </div>
          <div className="text-xs text-[#6F685F]">
            自动提取角色立绘与内置 Lorebook 世界书，默认开启严格记忆隔离
          </div>
        </div>
      )}

      {/* Layer 2: Character Portrait Stage */}
      <main className="relative z-10 flex-1 flex items-end justify-center overflow-hidden px-8 pb-4">
        <div
          className={`relative flex flex-col items-center justify-end transition-all duration-500 ease-out ${cameraTransformClass(
            currentBeat?.camera,
          )}`}
        >
          {avatarSrc ? (
            <img
              src={avatarSrc}
              alt={activeCard?.name ?? "Character"}
              className="max-h-[52vh] max-w-[380px] object-contain rounded-2xl shadow-[0_20px_50px_rgba(28,24,20,0.18)] border border-[#23201D]/10 bg-[#FAF8F4]"
            />
          ) : (
            <div className="w-[290px] rounded-2xl bg-[#FAF8F4]/92 border border-[#23201D]/10 backdrop-blur-md shadow-[0_16px_42px_rgba(28,24,20,0.10)] flex flex-col items-center justify-center gap-2.5 p-6 text-center">
              <div className="w-12 h-12 rounded-full bg-[#C96442]/12 border border-[#C96442]/25 flex items-center justify-center font-serif text-xl text-[#C96442]">
                ✦
              </div>
              <div className="font-serif text-base font-semibold text-[#23201D]">
                {activeCard?.name ?? "伊蕾娜"}
              </div>
              <div className="font-serif text-xs text-[#6F685F] leading-relaxed line-clamp-4">
                {activeCard?.description}
              </div>
            </div>
          )}
        </div>
      </main>

      {/* Layer 4: Warm Editorial Dialogue Card & Composer */}
      <section className="relative z-20 px-6 pb-5 pt-1 max-w-4xl w-full mx-auto flex flex-col gap-2.5">
        <div
          onClick={advanceBeat}
          className="relative rounded-2xl bg-[#FAF8F4]/95 backdrop-blur-xl border border-[#23201D]/12 px-6 py-4 shadow-[0_12px_36px_rgba(28,24,20,0.12)] cursor-pointer min-h-[132px] flex flex-col justify-between"
        >
          <div className="flex items-center justify-between gap-2 mb-2.5 pb-2 border-b border-[#23201D]/8">
            <div className="flex items-center gap-2">
              <span className="font-serif text-sm font-semibold text-[#23201D]">
                {currentBeat?.speakerId ?? activeCard?.name ?? "旁白"}
              </span>
              <span className={`px-2 py-0.5 rounded-full text-[10.5px] font-medium border ${emotionMeta.color}`}>
                {emotionMeta.label}
              </span>
              {currentBeats.length > 1 && (
                <span className="font-mono text-[11px] text-[#8C847A]">
                  {beatIndex + 1} / {currentBeats.length}
                </span>
              )}
            </div>

            <div
              className="flex items-center gap-1.5"
              onClick={(e) => e.stopPropagation()}
            >
              <button
                type="button"
                onClick={() => setVoiceOn((v) => !v)}
                className={`px-2.5 py-1 rounded-lg text-[11px] font-medium border transition-colors ${
                  voiceOn
                    ? "bg-[#C96442]/12 border-[#C96442]/30 text-[#A8492A]"
                    : "bg-[#F2EDE4] border-[#23201D]/10 text-[#7A7268]"
                }`}
              >
                {voiceOn ? "语音开" : "静音"}
              </button>
              <button
                type="button"
                onClick={() => setAutoPlay((v) => !v)}
                className={`px-2.5 py-1 rounded-lg text-[11px] font-medium border transition-colors ${
                  autoPlay
                    ? "bg-[#23201D] border-[#23201D] text-[#FAF8F4]"
                    : "bg-[#F2EDE4] border-[#23201D]/10 text-[#6F685F]"
                }`}
              >
                {autoPlay ? "自动中" : "自动"}
              </button>
              <button
                type="button"
                onClick={handleGenerateCg}
                disabled={cgGenerating || !latestStageTurn}
                className="px-2.5 py-1 rounded-lg text-[11px] font-medium bg-[#F2EDE4] hover:bg-[#EAE3D7] border border-[#23201D]/12 text-[#23201D] disabled:opacity-45 transition-colors"
              >
                {cgGenerating ? "绘制中…" : "绘制插画"}
              </button>
              {latestStageTurn?.cgPath && (
                <button
                  type="button"
                  onClick={() => setCgOverlayPath(latestStageTurn.cgPath ?? null)}
                  className="px-2.5 py-1 rounded-lg text-[11px] font-medium bg-[#C96442] text-[#FAF8F4]"
                >
                  查看插画
                </button>
              )}
            </div>
          </div>

          <p className="font-serif text-[16px] leading-[1.9] text-[#23201D] min-h-[52px] whitespace-pre-wrap tracking-[0.01em]">
            {sending
              ? "正在续写这一页旅途……"
              : currentBeat
                ? currentBeat.displayText.slice(0, typedLen)
                : "写下一句话或一个行动，翻开《妮可冒险谭》的新一页。"}
          </p>

          {currentBeat && beatIndex < currentBeats.length - 1 && (
            <div className="text-right text-[11px] font-medium text-[#C96442] mt-1">
              点击或按 Space 继续 ▾
            </div>
          )}
        </div>

        {/* Action Sparks */}
        {!sending && latestStageTurn && latestStageTurn.suggestedActions.length > 0 && (
          <div className="flex flex-wrap gap-2">
            {latestStageTurn.suggestedActions.map((spark, idx) => (
              <button
                type="button"
                key={`${idx}-${spark}`}
                onClick={() => void handleSend(spark)}
                className="px-3.5 py-1.5 rounded-full bg-[#FAF8F4]/92 hover:bg-[#FFFFFF] border border-[#23201D]/12 hover:border-[#C96442]/45 text-xs font-medium text-[#4A443E] hover:text-[#B85432] shadow-[0_2px_8px_rgba(28,24,20,0.06)] transition-all"
              >
                {spark}
              </button>
            ))}
          </div>
        )}

        {/* Free Dialogue / Action Composer */}
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void handleSend();
          }}
          className="flex items-center gap-2 rounded-2xl bg-[#FAF8F4]/96 border border-[#23201D]/12 p-1.5 shadow-[0_6px_22px_rgba(28,24,20,0.08)]"
        >
          <input
            type="text"
            value={inputText}
            onChange={(e) => setInputText(e.target.value)}
            disabled={sending || !activeSession}
            placeholder="写下你的台词或行动（例如：*推开旅店的木门* 这场雨下得真久啊……）"
            className="flex-1 px-3.5 py-2 bg-transparent focus:outline-none text-sm text-[#23201D] placeholder:text-[#9A9288]"
          />
          <button
            type="submit"
            disabled={sending || !inputText.trim() || !activeSession}
            className="px-5 py-2 rounded-xl bg-[#C96442] hover:bg-[#B55434] text-[#FAF8F4] text-sm font-medium disabled:opacity-45 transition-colors"
          >
            {sending ? "续写中…" : "续写"}
          </button>
        </form>
      </section>

      {/* Characters & Chapters Drawer */}
      {drawerOpen && (
        <aside className="absolute inset-y-0 left-0 z-40 w-[340px] bg-[#FAF8F4]/98 backdrop-blur-2xl border-r border-[#23201D]/10 p-5 flex flex-col gap-4 shadow-[12px_0_40px_rgba(28,24,20,0.14)]">
          <div className="flex items-center justify-between">
            <h2 className="font-serif text-base font-semibold text-[#23201D]">冒险谭 · 人物与篇章</h2>
            <button type="button" onClick={() => setDrawerOpen(false)} className="text-[#6F685F] hover:text-[#23201D] text-xs font-medium">
              收起
            </button>
          </div>

          <div>
            <input
              ref={fileInputRef}
              type="file"
              accept=".png,.json"
              className="hidden"
              onChange={(e) => void handleImportFiles(e.target.files)}
            />
            <button
              type="button"
              onClick={() => fileInputRef.current?.click()}
              className="w-full py-2.5 px-3 rounded-xl border border-dashed border-[#C96442]/45 bg-[#C96442]/6 hover:bg-[#C96442]/12 text-xs font-medium text-[#A8492A] transition-colors"
            >
              + 导入 SillyTavern 角色卡 (PNG / JSON)
            </button>
          </div>

          <div className="flex flex-col gap-1.5 overflow-y-auto max-h-[38%]">
            <div className="text-[11px] text-[#7A7268] font-medium">同行人物</div>
            {cards.map((card) => (
              <div
                key={card.id}
                className="flex items-center justify-between px-3 py-2.5 rounded-xl bg-[#F2EDE4]/80 border border-[#23201D]/8"
              >
                <div className="min-w-0 pr-2">
                  <div className="font-serif text-xs font-semibold text-[#23201D] truncate">{card.name}</div>
                  <div className="text-[10.5px] text-[#7A7268] mt-0.5">
                    {card.memoryScope === "companion_shared" ? "主伴侣预设" : "外部角色卡 · 隔离"} · 世界书 {card.lorebook.length}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={async () => {
                    const created = await theaterApi.createSession(card.id);
                    setActiveSession(created);
                    setBeatIndex(0);
                    const state = await theaterApi.getState();
                    setSessions(state.sessions);
                    setDrawerOpen(false);
                  }}
                  className="px-2.5 py-1 rounded-lg bg-[#C96442] hover:bg-[#B55434] text-[11px] font-medium text-[#FAF8F4] shrink-0"
                >
                  新开一篇
                </button>
              </div>
            ))}
          </div>

          <div className="flex flex-col gap-1.5 flex-1 overflow-y-auto">
            <div className="text-[11px] text-[#7A7268] font-medium">篇章存档</div>
            {sessions.map((s) => (
              <button
                type="button"
                key={s.id}
                onClick={async () => {
                  const loaded = await theaterApi.getSession(s.id);
                  setActiveSession(loaded);
                  setBeatIndex(0);
                  setDrawerOpen(false);
                }}
                className={`text-left px-3 py-2.5 rounded-xl border transition-colors ${
                  activeSession?.id === s.id
                    ? "bg-[#C96442]/10 border-[#C96442]/35"
                    : "bg-[#F2EDE4]/60 border-[#23201D]/8 hover:bg-[#EFE9DE]"
                }`}
              >
                <div className="font-serif text-xs font-semibold text-[#23201D] truncate">{s.title}</div>
                <div className="text-[10.5px] text-[#7A7268] mt-0.5">
                  共 {s.turnCount} 幕 · {s.memoryScope === "companion_shared" ? "共享记忆" : "记忆隔离"}
                </div>
              </button>
            ))}
          </div>
        </aside>
      )}

      {/* Backlog & Branch Rewind Drawer */}
      {backlogOpen && activeSession && (
        <aside className="absolute inset-y-0 right-0 z-40 w-[380px] bg-[#FAF8F4]/98 backdrop-blur-2xl border-l border-[#23201D]/10 p-5 flex flex-col gap-3 shadow-[-12px_0_40px_rgba(28,24,20,0.14)]">
          <div className="flex items-center justify-between">
            <h2 className="font-serif text-base font-semibold text-[#23201D]">篇章回溯与分支</h2>
            <button type="button" onClick={() => setBacklogOpen(false)} className="text-[#6F685F] hover:text-[#23201D] text-xs font-medium">
              关闭
            </button>
          </div>
          <div className="flex-1 overflow-y-auto flex flex-col gap-2.5 pr-1">
            {activeSession.turns.map((turn, index) => (
              <div
                key={turn.id}
                className="p-3.5 rounded-xl bg-[#F2EDE4]/80 border border-[#23201D]/8 flex flex-col gap-1.5"
              >
                <div className="flex items-center justify-between text-[11px] text-[#7A7268]">
                  <span>第 {index + 1} 幕 · {turn.role === "user" ? "你的行动" : "旅途叙事"}</span>
                  <button
                    type="button"
                    onClick={() => void handleRewind(index + 1)}
                    className="text-[#C96442] font-medium hover:underline"
                  >
                    回溯到此
                  </button>
                </div>
                {turn.userInput ? (
                  <p className="text-xs text-[#4A443E]">{turn.userInput}</p>
                ) : (
                  turn.beats.map((b) => (
                    <p key={b.sequence} className="font-serif text-xs text-[#23201D] leading-relaxed">
                      <span className="font-sans font-semibold text-[#A8492A]">{b.speakerId}：</span>
                      {b.displayText}
                    </p>
                  ))
                )}
              </div>
            ))}
          </div>
        </aside>
      )}

      {/* Layer 3: Full Event CG Overlay */}
      {cgOverlayPath && (
        <div
          onClick={() => setCgOverlayPath(null)}
          className="absolute inset-0 z-50 bg-[#1B1815]/85 backdrop-blur-md flex flex-col items-center justify-center p-8 cursor-pointer"
        >
          <img
            src={convertFileSrc(cgOverlayPath)}
            alt="Event CG"
            className="max-w-full max-h-[82vh] rounded-2xl shadow-2xl border border-white/20"
          />
          <span className="mt-3 text-xs text-[#E8E2D8]">点击任意处返回《妮可冒险谭》</span>
        </div>
      )}
    </div>
  );
}
