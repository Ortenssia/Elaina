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
  gentle: { label: "温柔", color: "text-amber-200 border-amber-300/40 bg-amber-500/15" },
  happy: { label: "开心", color: "text-yellow-200 border-yellow-300/40 bg-yellow-500/15" },
  surprised: { label: "惊讶", color: "text-sky-200 border-sky-300/40 bg-sky-500/15" },
  shy: { label: "害羞", color: "text-rose-200 border-rose-300/40 bg-rose-500/15" },
  sad: { label: "低落", color: "text-indigo-200 border-indigo-300/40 bg-indigo-500/15" },
  angry: { label: "生气", color: "text-red-200 border-red-300/40 bg-red-500/15" },
  teasing: { label: "打趣", color: "text-fuchsia-200 border-fuchsia-300/40 bg-fuchsia-500/15" },
  calm: { label: "平静", color: "text-slate-200 border-slate-300/35 bg-slate-500/15" },
};

function backdropGradientForMood(lighting?: string | null, bgmMood?: string | null): string {
  const key = `${lighting ?? ""} ${bgmMood ?? ""}`.toLowerCase();
  if (key.includes("rain") || key.includes("night") || key.includes("moon")) {
    return "radial-gradient(circle at 50% 28%, rgba(56,78,132,0.55), rgba(13,17,32,0.96) 72%)";
  }
  if (key.includes("warm") || key.includes("fire") || key.includes("sunset") || key.includes("dusk")) {
    return "radial-gradient(circle at 50% 30%, rgba(164,96,64,0.45), rgba(20,16,28,0.96) 72%)";
  }
  if (key.includes("forest") || key.includes("morning")) {
    return "radial-gradient(circle at 50% 28%, rgba(52,118,96,0.42), rgba(14,22,26,0.96) 72%)";
  }
  return "radial-gradient(circle at 50% 28%, rgba(92,74,148,0.42), rgba(13,13,24,0.96) 74%)";
}

function cameraTransformClass(camera?: string | null): string {
  switch (camera) {
    case "close_up":
      return "scale-[1.09] translate-y-2";
    case "wide":
      return "scale-[0.94] -translate-y-1";
    case "shake":
      return "scale-[1.03] animate-pulse";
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

  // Beat playback & typewriter state
  const [beatIndex, setBeatIndex] = useState(0);
  const [typedLen, setTypedLen] = useState(0);
  const [autoPlay, setAutoPlay] = useState(false);
  const [voiceOn, setVoiceOn] = useState(true);

  // Input & async status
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
      showNotice(`剧场初始化失败：${String(err)}`);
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

  // Typewriter reveal for current beat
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

  // Beat N playback + Beat N+1 voice prefetch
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
    // Prefetch Beat N+1 while Beat N starts synthesizing/playing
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
        // Ignore audio autoplay / device issues silently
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

  // Auto-play timer
  useEffect(() => {
    if (!autoPlay || !currentBeat) return;
    if (typedLen < currentBeat.displayText.length) return;
    if (beatIndex >= currentBeats.length - 1) return;
    const wait = Math.max(1200, currentBeat.pauseAfterMs + 1400);
    const timer = window.setTimeout(() => setBeatIndex((i) => i + 1), wait);
    return () => window.clearTimeout(timer);
  }, [autoPlay, currentBeat, typedLen, beatIndex, currentBeats.length]);

  // Keyboard shortcuts (Space advances when not typing in input)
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
      showNotice(`推进剧情失败：${String(err)}`);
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
        updated.flowbackOptIn ? "已开启剧情记忆回流至主伴侣" : "已关闭剧情记忆回流",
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
        showNotice(res.status === "cache_hit" ? "已加载缓存事件 CG" : "已绘制这一刻的事件 CG");
      } else {
        showNotice(res.detail ?? "请先在魔力回路中配置生图模型以绘制 CG");
      }
    } catch (err) {
      showNotice(`CG 绘制失败：${String(err)}`);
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
      className="relative w-full h-full overflow-hidden select-none bg-[#0d0d18] text-slate-100 flex flex-col font-sans"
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
      {/* Layer 1: Scene Background & Atmosphere */}
      <div
        className="absolute inset-0 transition-all duration-1000"
        style={{
          background: backdropGradientForMood(
            activeSession?.currentLighting,
            activeSession?.currentBgmMood,
          ),
        }}
      />
      {backgroundSrc && (
        <img
          src={backgroundSrc}
          alt="Scene Backdrop"
          className="absolute inset-0 w-full h-full object-cover opacity-75 transition-opacity duration-1000"
        />
      )}
      <div className="absolute inset-0 bg-gradient-to-t from-[#090912]/95 via-[#090912]/35 to-[#090912]/65 pointer-events-none" />

      {/* Top Compact Theater Bar (Draggable) */}
      <header
        data-tauri-drag-region
        className="relative z-30 flex items-center justify-between px-5 py-3 border-b border-white/10 bg-[#0c0c18]/70 backdrop-blur-xl"
      >
        <div className="flex items-center gap-3">
          <button
            onClick={() => setDrawerOpen((v) => !v)}
            className="px-3 py-1.5 rounded-xl bg-white/10 hover:bg-white/15 border border-white/15 text-xs font-medium transition-colors"
          >
            🎭 角色与剧本 ({sessions.length})
          </button>
          <div className="flex flex-col">
            <span className="text-sm font-semibold tracking-wide text-amber-100/95">
              {activeSession?.title ?? "视觉小说剧场"}
            </span>
            <span className="text-[11px] text-slate-400">
              {activeCard?.name ?? "未选择角色"}
              {activeSession?.currentSceneTag ? ` · 场景 ${activeSession.currentSceneTag}` : ""}
            </span>
          </div>
        </div>

        <div className="flex items-center gap-2">
          {/* Explicit Memory Firewall Pill */}
          {activeSession && (
            <div className="flex items-center gap-1.5">
              <button
                onClick={handleToggleMemoryScope}
                className={`px-2.5 py-1 rounded-full text-[11px] border transition-colors ${
                  activeSession.memoryScope === "companion_shared"
                    ? "bg-amber-400/15 border-amber-300/40 text-amber-200"
                    : "bg-emerald-400/12 border-emerald-300/35 text-emerald-200"
                }`}
                title="点击切换记忆防火墙策略（外部角色卡强制隔离）"
              >
                {activeSession.memoryScope === "companion_shared"
                  ? "✨ 与伴侣共享记忆"
                  : "🔒 记忆隔离中"}
              </button>
              {activeSession.memoryScope === "companion_shared" && (
                <button
                  onClick={handleToggleFlowback}
                  className={`px-2 py-1 rounded-full text-[11px] border transition-colors ${
                    activeSession.flowbackOptIn
                      ? "bg-violet-400/20 border-violet-300/45 text-violet-100"
                      : "bg-white/5 border-white/15 text-slate-400"
                  }`}
                  title="是否允许本剧场剧情写入主伴侣长期记忆"
                >
                  {activeSession.flowbackOptIn ? "回流已开" : "回流关闭"}
                </button>
              )}
            </div>
          )}

          <button
            onClick={() => setBacklogOpen((v) => !v)}
            className="px-2.5 py-1 rounded-xl bg-white/8 hover:bg-white/15 border border-white/10 text-xs text-slate-200"
          >
            回溯
          </button>
          <button
            onClick={handleCloseWindow}
            className="w-7 h-7 rounded-full bg-white/8 hover:bg-rose-500/70 flex items-center justify-center text-xs transition-colors"
            title="关闭剧场"
          >
            ✕
          </button>
        </div>
      </header>

      {/* Toast Notice */}
      {notice && (
        <div className="absolute top-16 left-1/2 -translate-x-1/2 z-50 px-4 py-1.5 rounded-full bg-[#16162a]/90 border border-amber-300/35 text-xs text-amber-100 shadow-2xl">
          {notice}
        </div>
      )}

      {/* Drag-and-Drop Overlay for SillyTavern Chara Card v2 */}
      {dragOver && (
        <div className="absolute inset-0 z-50 bg-[#0d0d1c]/85 backdrop-blur-md border-2 border-dashed border-amber-300/70 m-4 rounded-3xl flex flex-col items-center justify-center gap-2">
          <div className="text-2xl">🃏</div>
          <div className="text-base font-semibold text-amber-100">
            松开即可导入 SillyTavern 角色卡 (PNG / JSON)
          </div>
          <div className="text-xs text-slate-400">
            自动提取立绘与内置 Lorebook 世界书，默认开启严格记忆隔离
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
              className="max-h-[54vh] max-w-[380px] object-contain rounded-2xl shadow-[0_24px_64px_rgba(0,0,0,0.65)] border border-white/10"
            />
          ) : (
            <div className="w-[260px] h-[340px] rounded-3xl bg-gradient-to-b from-white/10 to-white/5 border border-white/15 backdrop-blur-md shadow-[0_24px_64px_rgba(0,0,0,0.5)] flex flex-col items-center justify-center gap-3 p-6 text-center">
              <div className="w-20 h-20 rounded-full bg-amber-300/15 border border-amber-200/35 flex items-center justify-center text-3xl">
                ✦
              </div>
              <div className="text-base font-semibold text-amber-100">
                {activeCard?.name ?? "伊蕾娜"}
              </div>
              <div className="text-xs text-slate-300/80 leading-relaxed line-clamp-4">
                {activeCard?.description}
              </div>
            </div>
          )}
        </div>
      </main>

      {/* Layer 4: Galgame Dialogue Box & Free Input */}
      <section className="relative z-20 px-6 pb-5 pt-2 max-w-5xl w-full mx-auto flex flex-col gap-2.5">
        {/* Main Translucent Dialogue Box */}
        <div
          onClick={advanceBeat}
          className="relative rounded-2xl bg-[#101122]/84 backdrop-blur-xl border border-white/15 px-6 py-4 shadow-[0_12px_40px_rgba(0,0,0,0.6)] cursor-pointer min-h-[126px] flex flex-col justify-between"
        >
          <div className="flex items-center justify-between gap-2 mb-2">
            <div className="flex items-center gap-2">
              <span className="px-3 py-0.5 rounded-full bg-amber-300/15 border border-amber-300/35 text-amber-100 text-xs font-semibold tracking-wide">
                {currentBeat?.speakerId ?? activeCard?.name ?? "旁白"}
              </span>
              <span className={`px-2 py-0.5 rounded-full text-[10px] border ${emotionMeta.color}`}>
                {emotionMeta.label}
              </span>
              {currentBeats.length > 1 && (
                <span className="text-[11px] text-slate-400">
                  {beatIndex + 1} / {currentBeats.length}
                </span>
              )}
            </div>

            <div
              className="flex items-center gap-1.5"
              onClick={(e) => e.stopPropagation()}
            >
              <button
                onClick={() => setVoiceOn((v) => !v)}
                className={`px-2 py-1 rounded-lg text-[11px] border ${
                  voiceOn
                    ? "bg-amber-300/15 border-amber-300/35 text-amber-100"
                    : "bg-white/5 border-white/10 text-slate-400"
                }`}
              >
                {voiceOn ? "🔊 语音开" : "🔇 静音"}
              </button>
              <button
                onClick={() => setAutoPlay((v) => !v)}
                className={`px-2 py-1 rounded-lg text-[11px] border ${
                  autoPlay
                    ? "bg-sky-400/20 border-sky-300/40 text-sky-100"
                    : "bg-white/5 border-white/10 text-slate-400"
                }`}
              >
                {autoPlay ? "▶ 自动中" : "自动"}
              </button>
              <button
                onClick={handleGenerateCg}
                disabled={cgGenerating || !latestStageTurn}
                className="px-2.5 py-1 rounded-lg text-[11px] bg-violet-500/20 hover:bg-violet-500/30 border border-violet-300/35 text-violet-100 disabled:opacity-45"
              >
                {cgGenerating ? "绘制中…" : "🎨 绘制这一刻"}
              </button>
              {latestStageTurn?.cgPath && (
                <button
                  onClick={() => setCgOverlayPath(latestStageTurn.cgPath ?? null)}
                  className="px-2 py-1 rounded-lg text-[11px] bg-amber-500/20 border border-amber-300/40 text-amber-100"
                >
                  查看 CG
                </button>
              )}
            </div>
          </div>

          <p className="text-[15px] leading-relaxed text-slate-100/95 min-h-[48px] whitespace-pre-wrap">
            {sending
              ? "正在编织下一幕演出……"
              : currentBeat
                ? currentBeat.displayText.slice(0, typedLen)
                : "输入任意台词或行动，开始这一幕故事。"}
          </p>

          {currentBeat && beatIndex < currentBeats.length - 1 && (
            <div className="text-right text-[11px] text-amber-200/80 mt-1">
              点击或按 Space 继续 ▾
            </div>
          )}
        </div>

        {/* Action Sparks */}
        {!sending && latestStageTurn && latestStageTurn.suggestedActions.length > 0 && (
          <div className="flex flex-wrap gap-2">
            {latestStageTurn.suggestedActions.map((spark, idx) => (
              <button
                key={`${idx}-${spark}`}
                onClick={() => void handleSend(spark)}
                className="px-3 py-1.5 rounded-full bg-white/8 hover:bg-amber-300/20 border border-white/15 hover:border-amber-300/40 text-xs text-slate-200 transition-all"
              >
                ✦ {spark}
              </button>
            ))}
          </div>
        )}

        {/* Free Dialogue / Action Input */}
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void handleSend();
          }}
          className="flex items-center gap-2"
        >
          <input
            type="text"
            value={inputText}
            onChange={(e) => setInputText(e.target.value)}
            disabled={sending || !activeSession}
            placeholder="输入对话或行动描写（如：*推开旅店木门* 这场雨下得真大啊……）"
            className="flex-1 px-4 py-2.5 rounded-xl bg-[#111326]/90 border border-white/15 focus:border-amber-300/50 focus:outline-none text-sm text-slate-100 placeholder:text-slate-500"
          />
          <button
            type="submit"
            disabled={sending || !inputText.trim() || !activeSession}
            className="px-5 py-2.5 rounded-xl bg-amber-300/90 hover:bg-amber-200 text-[#131220] text-sm font-semibold disabled:opacity-45 transition-colors"
          >
            {sending ? "演出中…" : "演出"}
          </button>
        </form>
      </section>

      {/* Card & Session Drawer */}
      {drawerOpen && (
        <aside className="absolute inset-y-0 left-0 z-40 w-[340px] bg-[#0e0f1e]/95 backdrop-blur-2xl border-r border-white/15 p-4 flex flex-col gap-4 shadow-2xl">
          <div className="flex items-center justify-between">
            <h2 className="text-sm font-semibold text-amber-100">角色卡与剧场存档</h2>
            <button onClick={() => setDrawerOpen(false)} className="text-slate-400 hover:text-white text-xs">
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
              onClick={() => fileInputRef.current?.click()}
              className="w-full py-2 px-3 rounded-xl border border-dashed border-amber-300/45 bg-amber-400/10 hover:bg-amber-400/15 text-xs text-amber-100 transition-colors"
            >
              + 导入 SillyTavern 角色卡 (PNG / JSON)
            </button>
          </div>

          <div className="flex flex-col gap-1.5 overflow-y-auto max-h-[38%]">
            <div className="text-[11px] text-slate-400 font-medium">角色库</div>
            {cards.map((card) => (
              <div
                key={card.id}
                className="flex items-center justify-between px-3 py-2 rounded-xl bg-white/5 border border-white/10"
              >
                <div className="min-w-0">
                  <div className="text-xs font-medium text-slate-100 truncate">{card.name}</div>
                  <div className="text-[10px] text-slate-400">
                    {card.memoryScope === "companion_shared" ? "主伴侣预设" : "外部角色卡 · 隔离"} · Lorebook {card.lorebook.length}
                  </div>
                </div>
                <button
                  onClick={async () => {
                    const created = await theaterApi.createSession(card.id);
                    setActiveSession(created);
                    setBeatIndex(0);
                    const state = await theaterApi.getState();
                    setSessions(state.sessions);
                    setDrawerOpen(false);
                  }}
                  className="px-2.5 py-1 rounded-lg bg-amber-300/20 hover:bg-amber-300/30 text-[11px] text-amber-100 shrink-0"
                >
                  新开一幕
                </button>
              </div>
            ))}
          </div>

          <div className="flex flex-col gap-1.5 flex-1 overflow-y-auto">
            <div className="text-[11px] text-slate-400 font-medium">剧本存档</div>
            {sessions.map((s) => (
              <button
                key={s.id}
                onClick={async () => {
                  const loaded = await theaterApi.getSession(s.id);
                  setActiveSession(loaded);
                  setBeatIndex(0);
                  setDrawerOpen(false);
                }}
                className={`text-left px-3 py-2 rounded-xl border transition-colors ${
                  activeSession?.id === s.id
                    ? "bg-amber-300/15 border-amber-300/40"
                    : "bg-white/5 border-white/10 hover:bg-white/10"
                }`}
              >
                <div className="text-xs font-medium text-slate-100 truncate">{s.title}</div>
                <div className="text-[10px] text-slate-400">
                  共 {s.turnCount} 幕 · {s.memoryScope === "companion_shared" ? "共享" : "隔离"}
                </div>
              </button>
            ))}
          </div>
        </aside>
      )}

      {/* Backlog & Branch Rewind Drawer */}
      {backlogOpen && activeSession && (
        <aside className="absolute inset-y-0 right-0 z-40 w-[380px] bg-[#0e0f1e]/95 backdrop-blur-2xl border-l border-white/15 p-4 flex flex-col gap-3 shadow-2xl">
          <div className="flex items-center justify-between">
            <h2 className="text-sm font-semibold text-amber-100">剧情回溯与分支重开</h2>
            <button onClick={() => setBacklogOpen(false)} className="text-slate-400 hover:text-white text-xs">
              关闭
            </button>
          </div>
          <div className="flex-1 overflow-y-auto flex flex-col gap-2.5 pr-1">
            {activeSession.turns.map((turn, index) => (
              <div
                key={turn.id}
                className="p-3 rounded-xl bg-white/5 border border-white/10 flex flex-col gap-1.5"
              >
                <div className="flex items-center justify-between text-[11px] text-slate-400">
                  <span>第 {index + 1} 幕 · {turn.role === "user" ? "玩家" : "舞台"}</span>
                  <button
                    onClick={() => void handleRewind(index + 1)}
                    className="text-amber-300 hover:underline"
                  >
                    回溯到此
                  </button>
                </div>
                {turn.userInput ? (
                  <p className="text-xs text-sky-200">{turn.userInput}</p>
                ) : (
                  turn.beats.map((b) => (
                    <p key={b.sequence} className="text-xs text-slate-200 leading-relaxed">
                      <span className="text-amber-200 font-medium">{b.speakerId}：</span>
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
          className="absolute inset-0 z-50 bg-black/85 backdrop-blur-md flex flex-col items-center justify-center p-8 cursor-pointer"
        >
          <img
            src={convertFileSrc(cgOverlayPath)}
            alt="Event CG"
            className="max-w-full max-h-[82vh] rounded-2xl shadow-2xl border border-white/20"
          />
          <span className="mt-3 text-xs text-slate-300">点击任意处返回剧场</span>
        </div>
      )}
    </div>
  );
}
