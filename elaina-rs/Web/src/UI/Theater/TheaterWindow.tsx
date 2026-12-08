import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import MascotCanvas from "../../components/MascotCanvas";
import { commandBus } from "../../Service/commandBus";
import { listenObjectEvents } from "../../Service/eventBus";
import { createMouthSignal } from "../../Service/mouthSignal";
import {
  fileToBase64,
  inferTheaterWeather,
  isTheaterNarratorSpeaker,
  mapTheaterCameraToStageCue,
  mapTheaterEmotionToMascotMood,
  resolveCardExpressionSprite,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterSession,
  type TheaterSessionSummary,
  type TheaterStageBeat,
  type TheaterTurn,
  type TheaterVoiceBinding,
  type TheaterWeatherKind,
} from "../../Service/theaterApi";
import BackdropStage from "./BackdropStage";

const TheaterTypewriterText = React.memo(function TheaterTypewriterText({
  text,
  beatKey,
  revealNonce,
  onDoneChange,
}: {
  text: string;
  beatKey: string;
  revealNonce: number;
  onDoneChange: (done: boolean) => void;
}) {
  const [typedLen, setTypedLen] = useState(0);
  const onDoneRef = useRef(onDoneChange);
  onDoneRef.current = onDoneChange;

  useEffect(() => {
    const total = text.length;
    if (total === 0) {
      setTypedLen(0);
      onDoneRef.current(true);
      return;
    }
    setTypedLen(0);
    onDoneRef.current(false);
    const timer = window.setInterval(() => {
      setTypedLen((prev) => {
        const next = Math.min(total, prev + 2);
        if (next >= total) {
          window.clearInterval(timer);
          onDoneRef.current(true);
        }
        return next;
      });
    }, 24);
    return () => window.clearInterval(timer);
  }, [beatKey, text]);

  useEffect(() => {
    if (revealNonce === 0) return;
    setTypedLen(text.length);
    onDoneRef.current(true);
  }, [revealNonce, text.length]);

  return <>{text.slice(0, typedLen)}</>;
});

const EMOTION_BADGE: Record<string, { label: string; color: string }> = {
  gentle: { label: "温柔", color: "text-[#DFC086] border-[#C4A265]/42 bg-[#8E526B]/34" },
  happy: { label: "开心", color: "text-[#DFC086] border-[#DFC086]/48 bg-[#C4A265]/18" },
  surprised: { label: "惊讶", color: "text-[#7CC2F0] border-[#7CC2F0]/42 bg-[#3B66B8]/30" },
  shy: { label: "害羞", color: "text-[#F7B6C1] border-[#9E3B49]/52 bg-[#9E3B49]/36" },
  sad: { label: "低落", color: "text-[#B8C4E0] border-[#7CC2F0]/32 bg-[#2A334B]/48" },
  angry: { label: "生气", color: "text-[#F7A3AE] border-[#9E3B49]/58 bg-[#9E3B49]/44" },
  teasing: { label: "打趣", color: "text-[#F5F0E8] border-[#C4A265]/42 bg-[#8E526B]/45" },
  proud: { label: "得意", color: "text-[#DFC086] border-[#DFC086]/48 bg-[#8E526B]/36" },
  smug: { label: "狡黠", color: "text-[#F5F0E8] border-[#C4A265]/42 bg-[#8E526B]/45" },
  calm: { label: "平静", color: "text-[#DDD6DF] border-[#C4A265]/32 bg-[#231F27]/78" },
};

/** Dark Wandering Witch twilight washes tuned for theatrical depth and AAA contrast. */
function backdropWashForMood(lighting?: string | null, bgmMood?: string | null): string {
  const key = `${lighting ?? ""} ${bgmMood ?? ""}`.toLowerCase();
  if (key.includes("snow") || key.includes("moon")) {
    return "radial-gradient(circle at 50% 24%, #2B344D 0%, #1C2030 52%, #131520 100%)";
  }
  if (key.includes("rain") || key.includes("night")) {
    return "radial-gradient(circle at 50% 26%, #342A3B 0%, #211C28 54%, #15121B 100%)";
  }
  if (key.includes("warm") || key.includes("fire") || key.includes("sunset") || key.includes("dusk")) {
    return "radial-gradient(circle at 50% 28%, #47322D 0%, #271E26 54%, #17131B 100%)";
  }
  if (key.includes("forest") || key.includes("morning") || key.includes("sakura")) {
    return "radial-gradient(circle at 50% 24%, #3D2B3D 0%, #241D2B 55%, #17131D 100%)";
  }
  return "radial-gradient(circle at 50% 26%, #3E2E34 0%, #241E29 52%, #16131C 100%)";
}

function cameraTransformClass(camera?: string | null): string {
  switch (camera) {
    case "close_up":
      return "scale-[1.08] translate-y-2";
    case "wide":
      return "scale-[0.94] -translate-y-1";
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
  const [streamingTurn, setStreamingTurn] = useState<TheaterTurn | null>(null);
  const [liveAtmosphere, setLiveAtmosphere] = useState<{
    lighting?: string | null;
    bgmMood?: string | null;
    weather?: TheaterWeatherKind;
  } | null>(null);

  const [drawerOpen, setDrawerOpen] = useState(false);
  const [backlogOpen, setBacklogOpen] = useState(false);
  const [cgOverlayPath, setCgOverlayPath] = useState<string | null>(null);

  const [beatIndex, setBeatIndex] = useState(0);
  const [beatRevealDone, setBeatRevealDone] = useState(true);
  const [revealNonce, setRevealNonce] = useState(0);
  const [autoPlay, setAutoPlay] = useState(false);
  const [voiceOn, setVoiceOn] = useState(true);
  const [audioPlaying, setAudioPlaying] = useState(false);

  const [inputText, setInputText] = useState("");
  const [sending, setSending] = useState(false);
  const [cgGenerating, setCgGenerating] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [dragOver, setDragOver] = useState(false);

  const [editingVoiceCardId, setEditingVoiceCardId] = useState<string | null>(null);
  const [voiceDraftMode, setVoiceDraftMode] = useState<"default" | "gpt-sovits-v5turbo">("default");
  const [voiceDraftModel, setVoiceDraftModel] = useState("");
  const [voiceDraftLang, setVoiceDraftLang] = useState("ja");
  const [voiceDraftRefAudio, setVoiceDraftRefAudio] = useState("");
  const [greetingSelections, setGreetingSelections] = useState<Record<string, number>>({});

  const audioRef = useRef<HTMLAudioElement | null>(null);
  const audioCtxRef = useRef<AudioContext | null>(null);
  const leaseTokenRef = useRef<number | null>(null);
  const prefetchCacheRef = useRef<Map<string, Promise<string | null>>>(new Map());
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const activeSessionIdRef = useRef<string | null>(null);
  const mouthSignalRef = useRef(createMouthSignal(0));
  const lipSyncRafRef = useRef<number | null>(null);

  useEffect(() => {
    const prevId = activeSessionIdRef.current;
    const nextId = activeSession?.id ?? null;
    activeSessionIdRef.current = nextId;
    if (prevId && nextId && prevId !== nextId) {
      prefetchCacheRef.current.clear();
    }
  }, [activeSession?.id]);

  const closeActiveAudioContext = useCallback(() => {
    const ctx = audioCtxRef.current;
    if (ctx) {
      audioCtxRef.current = null;
      if (ctx.state !== "closed") {
        void ctx.close().catch(() => {});
      }
    }
  }, []);

  const stopAudioAndLease = useCallback(() => {
    if (lipSyncRafRef.current !== null) {
      cancelAnimationFrame(lipSyncRafRef.current);
      lipSyncRafRef.current = null;
    }
    mouthSignalRef.current.reset();
    if (audioRef.current) {
      const activeAudio = audioRef.current;
      audioRef.current = null;
      activeAudio.onended = null;
      activeAudio.onpause = null;
      activeAudio.pause();
      if (typeof activeAudio.removeAttribute === "function") {
        activeAudio.removeAttribute("src");
      } else {
        activeAudio.src = "";
      }
      if (typeof activeAudio.load === "function") {
        activeAudio.load();
      }
    }
    closeActiveAudioContext();
    setAudioPlaying(false);
    const token = leaseTokenRef.current;
    if (token !== null) {
      leaseTokenRef.current = null;
      void theaterApi.releaseAudioLease(token).catch(() => {});
    }
  }, [closeActiveAudioContext]);

  useEffect(() => () => {
    stopAudioAndLease();
    prefetchCacheRef.current.clear();
  }, [stopAudioAndLease]);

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
        setStreamingTurn(null);
        setLiveAtmosphere(null);
        setBeatIndex(0);
      } else if (state.cards.length > 0) {
        const created = await theaterApi.createSession(state.cards[0].id);
        setActiveSession(created);
        setStreamingTurn(null);
        setLiveAtmosphere(null);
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

  // Subscribe to incremental Theater StageBeat & async Backdrop events
  useEffect(() => {
    let unlistenFn: (() => void) | null = null;
    let disposed = false;

    void listenObjectEvents((parsed) => {
      if (parsed.source !== "runtime.theater") return;
      const p = parsed.payload as any;
      if (!p || p.sessionId !== activeSessionIdRef.current) return;

      if (p.event === "turn_started") {
        setBeatIndex(0);
        setStreamingTurn({
          id: p.turnId ?? "streaming_turn",
          role: "stage",
          beats: [],
          suggestedActions: [],
          createdAt: new Date().toISOString(),
        });
      } else if (p.event === "stage_beat" && p.beat) {
        const incomingBeat = p.beat as TheaterStageBeat;
        setStreamingTurn((prev) => {
          const base: TheaterTurn = prev ?? {
            id: p.turnId ?? "streaming_turn",
            role: "stage",
            beats: [],
            suggestedActions: [],
            createdAt: new Date().toISOString(),
          };
          if (base.beats.some((b) => b.sequence === incomingBeat.sequence)) {
            return base;
          }
          return {
            ...base,
            beats: [...base.beats, incomingBeat],
          };
        });
      } else if (p.event === "atmosphere_changed") {
        setLiveAtmosphere({
          lighting: p.lighting ?? null,
          bgmMood: p.bgmMood ?? null,
          weather: (p.weather as TheaterWeatherKind) ?? "none",
        });
        setActiveSession((prev) =>
          prev
            ? {
                ...prev,
                currentSceneTag: p.sceneTag ?? prev.currentSceneTag,
                currentLighting: p.lighting ?? prev.currentLighting,
                currentBgmMood: p.bgmMood ?? prev.currentBgmMood,
              }
            : prev,
        );
      } else if (p.event === "backdrop_ready" && p.backgroundPath) {
        setActiveSession((prev) =>
          prev
            ? {
                ...prev,
                currentSceneTag: p.sceneTag ?? prev.currentSceneTag,
                currentLighting: p.lighting ?? prev.currentLighting,
                currentBackgroundPath: p.backgroundPath,
              }
            : prev,
        );
      } else if (p.event === "turn_finished") {
        setStreamingTurn((prev) =>
          prev
            ? {
                ...prev,
                suggestedActions: Array.isArray(p.suggestedActions) ? p.suggestedActions : prev.suggestedActions,
              }
            : prev,
        );
      }
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlistenFn = fn;
      }
    });

    return () => {
      disposed = true;
      unlistenFn?.();
    };
  }, []);

  const activeCard = useMemo(
    () => cards.find((c) => c.id === activeSession?.cardId) ?? cards[0] ?? null,
    [cards, activeSession?.cardId],
  );

  const latestStageTurn = useMemo(() => {
    if (streamingTurn && streamingTurn.beats.length > 0) {
      return streamingTurn;
    }
    if (!activeSession) return null;
    for (let i = activeSession.turns.length - 1; i >= 0; i--) {
      if (activeSession.turns[i].role === "stage" && activeSession.turns[i].beats.length > 0) {
        return activeSession.turns[i];
      }
    }
    return null;
  }, [activeSession, streamingTurn]);

  const currentBeats = latestStageTurn?.beats ?? [];
  const currentBeat: TheaterStageBeat | null =
    currentBeats[Math.min(beatIndex, Math.max(0, currentBeats.length - 1))] ?? null;

  useEffect(() => {
    if (!currentBeat || currentBeat.displayText.length === 0) {
      setBeatRevealDone(true);
    } else {
      setBeatRevealDone(false);
    }
  }, [currentBeat?.sequence, currentBeat?.displayText, latestStageTurn?.id]);

  const synthesizeBeat = useCallback(
    (beat: TheaterStageBeat): Promise<string | null> => {
      if (isTheaterNarratorSpeaker(beat.speakerId)) {
        return Promise.resolve(null);
      }
      const text = beat.speechText?.trim();
      if (!text) return Promise.resolve(null);

      const binding = activeCard?.voiceBinding;
      const language = binding?.language?.trim() || beat.speechLanguage || "ja";
      const provider = binding?.provider?.trim() || undefined;
      const model = binding?.model?.trim() || undefined;
      const refAudioPath = binding?.refAudioPath?.trim() || undefined;
      const style = binding?.style?.trim() || undefined;

      const key = `${beat.speakerId}|${provider ?? ""}|${model ?? ""}|${refAudioPath ?? ""}|${language}|${text}`;
      const existing = prefetchCacheRef.current.get(key);
      if (existing) return existing;

      const job = commandBus
        .prepareCachedSpeech(text, beat.emotion, language, {
          provider,
          model,
          refAudioPath,
          style,
        })
        .then((res) => (res && typeof res.wav_path === "string" ? res.wav_path : null))
        .catch(() => null);
      const cache = prefetchCacheRef.current;
      if (cache.size >= 24) {
        const oldestKey = cache.keys().next().value;
        if (oldestKey !== undefined) {
          cache.delete(oldestKey);
        }
      }
      cache.set(key, job);
      return job;
    },
    [activeCard?.voiceBinding],
  );

  useEffect(() => {
    if (!voiceOn || !currentBeat) {
      stopAudioAndLease();
      return;
    }
    let cancelled = false;
    const nextBeat = currentBeats[beatIndex + 1];
    if (nextBeat && nextBeat.speechText?.trim() && !isTheaterNarratorSpeaker(nextBeat.speakerId)) {
      void synthesizeBeat(nextBeat);
    }

    if (isTheaterNarratorSpeaker(currentBeat.speakerId) || !currentBeat.speechText?.trim()) {
      stopAudioAndLease();
      return;
    }

    void synthesizeBeat(currentBeat).then(async (wavPath) => {
      if (cancelled || !wavPath) return;
      try {
        stopAudioAndLease();
        const lease = await theaterApi.acquireAudioLease().catch(() => null);
        if (cancelled) {
          if (typeof lease?.token === "number") {
            void theaterApi.releaseAudioLease(lease.token).catch(() => {});
          }
          return;
        }
        leaseTokenRef.current = typeof lease?.token === "number" ? lease.token : null;

        const audio = new Audio(convertFileSrc(wavPath));
        audio.crossOrigin = "anonymous";
        audioRef.current = audio;

        let analyser: AnalyserNode | null = null;
        let freqData: Uint8Array<ArrayBuffer> | null = null;
        try {
          const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
          if (AudioCtx) {
            const audioCtx = new AudioCtx();
            audioCtxRef.current = audioCtx;
            const source = audioCtx.createMediaElementSource(audio);
            analyser = audioCtx.createAnalyser();
            analyser.fftSize = 64;
            source.connect(analyser);
            analyser.connect(audioCtx.destination);
            freqData = new Uint8Array(analyser.frequencyBinCount);
          }
        } catch {
          closeActiveAudioContext();
          analyser = null;
        }

        const driveLipSync = () => {
          if (cancelled || audio.paused || audio.ended) {
            mouthSignalRef.current.reset();
            return;
          }
          if (analyser && freqData) {
            analyser.getByteFrequencyData(freqData);
            let sum = 0;
            let low = 0;
            let high = 0;
            for (let i = 0; i < freqData.length; i++) {
              const v = freqData[i] / 255;
              sum += v;
              if (i < freqData.length / 2) low += v;
              else high += v;
            }
            const avg = Math.min(1, (sum / Math.max(1, freqData.length)) * 2.2);
            const form = low + high > 0.05 ? (high - low) / (low + high) : 0;
            mouthSignalRef.current.publish(avg, form);
          } else {
            mouthSignalRef.current.publish(0.42, Math.sin(performance.now() * 0.015) * 0.5);
          }
          lipSyncRafRef.current = requestAnimationFrame(driveLipSync);
        };

        const cleanupPlayback = () => {
          setAudioPlaying(false);
          mouthSignalRef.current.reset();
          if (lipSyncRafRef.current !== null) {
            cancelAnimationFrame(lipSyncRafRef.current);
            lipSyncRafRef.current = null;
          }
          if (audioRef.current === audio) {
            audioRef.current = null;
          }
          audio.onended = null;
          audio.onpause = null;
          if (typeof audio.removeAttribute === "function") {
            audio.removeAttribute("src");
          } else {
            audio.src = "";
          }
          if (typeof audio.load === "function") {
            audio.load();
          }
          const token = leaseTokenRef.current;
          if (token !== null) {
            leaseTokenRef.current = null;
            void theaterApi.releaseAudioLease(token).catch(() => {});
          }
          closeActiveAudioContext();
        };

        audio.onended = cleanupPlayback;
        audio.onpause = cleanupPlayback;
        setAudioPlaying(true);
        lipSyncRafRef.current = requestAnimationFrame(driveLipSync);
        await audio.play();
      } catch {
        stopAudioAndLease();
      }
    });

    return () => {
      cancelled = true;
    };
  }, [voiceOn, currentBeat, beatIndex, currentBeats, synthesizeBeat, stopAudioAndLease]);

  const advanceBeat = useCallback(() => {
    if (!currentBeat) return;
    if (!beatRevealDone) {
      setRevealNonce((n) => n + 1);
      setBeatRevealDone(true);
      return;
    }
    if (beatIndex < currentBeats.length - 1) {
      setBeatIndex((i) => i + 1);
    }
  }, [currentBeat, beatRevealDone, beatIndex, currentBeats.length]);

  useEffect(() => {
    if (!autoPlay || !currentBeat) return;
    if (!beatRevealDone) return;
    if (beatIndex >= currentBeats.length - 1) return;
    const wait = Math.max(1200, currentBeat.pauseAfterMs + 1400);
    const timer = window.setTimeout(() => setBeatIndex((i) => i + 1), wait);
    return () => window.clearTimeout(timer);
  }, [autoPlay, currentBeat, beatRevealDone, beatIndex, currentBeats.length]);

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
      setStreamingTurn(null);
      setActiveSession(res.session);
      setBeatIndex(0);
      const refreshed = await theaterApi.getState();
      setSessions(refreshed.sessions);
      if (res.loreMatched > 0) {
        showNotice(`世界书命中 ${res.loreMatched} 条设定`);
      }
    } catch (err) {
      setStreamingTurn(null);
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
      setStreamingTurn(null);
      setLiveAtmosphere(null);
      setBeatIndex(0);
      setDrawerOpen(false);
      showNotice(
        card.visualKind === "portrait_sprites"
          ? `已导入差分角色卡「${card.name}」（提取 ${Object.keys(card.expressionSprites ?? {}).length} 张表情立绘）`
          : `已导入角色卡「${card.name}」（默认记忆隔离）`,
      );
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
      setStreamingTurn(null);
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

  const handleSaveCardVoice = useCallback(async (cardId: string) => {
    try {
      const binding: TheaterVoiceBinding | null =
        voiceDraftMode === "default" && !voiceDraftRefAudio.trim()
          ? null
          : {
              provider: voiceDraftMode === "default" ? null : voiceDraftMode,
              model: voiceDraftModel.trim() || "default",
              language: voiceDraftLang,
              refAudioPath: voiceDraftRefAudio.trim() || null,
            };
      const updated = await theaterApi.updateCardVoice(cardId, binding);
      setCards((prev) => prev.map((c) => (c.id === updated.id ? updated : c)));
      setEditingVoiceCardId(null);
      prefetchCacheRef.current.clear();
      showNotice(binding ? `已更新「${updated.name}」的剧场声线绑定` : `已恢复「${updated.name}」为默认声线`);
    } catch (err) {
      showNotice(`声线绑定保存失败：${String(err)}`);
    }
  }, [voiceDraftMode, voiceDraftModel, voiceDraftLang, voiceDraftRefAudio, showNotice]);

  const handleCloseWindow = useCallback(() => {
    stopAudioAndLease();
    void commandBus.closeWindow("theater").catch(() => {});
  }, [stopAudioAndLease]);

  const backgroundSrc = activeSession?.currentBackgroundPath
    ? convertFileSrc(activeSession.currentBackgroundPath)
    : null;
  const effectiveLighting = liveAtmosphere?.lighting ?? activeSession?.currentLighting;
  const effectiveBgmMood = liveAtmosphere?.bgmMood ?? activeSession?.currentBgmMood;
  const effectiveWeather: TheaterWeatherKind =
    liveAtmosphere?.weather ??
    inferTheaterWeather(effectiveLighting, effectiveBgmMood, activeSession?.currentSceneTag);

  const resolvedSpritePath = resolveCardExpressionSprite(activeCard, currentBeat?.emotion);
  const spriteSrc = resolvedSpritePath ? convertFileSrc(resolvedSpritePath) : null;
  const avatarSrc = activeCard?.avatarPath ? convertFileSrc(activeCard.avatarPath) : null;
  const isNarrator = isTheaterNarratorSpeaker(currentBeat?.speakerId);

  const emotionMeta =
    EMOTION_BADGE[currentBeat?.emotion?.toLowerCase() ?? "calm"] ?? EMOTION_BADGE.calm;

  const isWaitingFirstStreamBeat = sending && (!streamingTurn || streamingTurn.beats.length === 0);

  return (
    <div
      className="relative w-full h-full overflow-hidden select-none bg-[#1B1721] text-[#F5F0E8] flex flex-col font-sans"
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
      {/* Classical Double-Gold Passe-Partout Inner Stage Frame */}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-[10px] border border-[#C4A265]/34 z-[35]"
      />

      {/* Layer 1: Dual-Buffer Twilight Watercolor Backdrop & Weather Particles */}
      <BackdropStage
        src={backgroundSrc}
        washGradient={backdropWashForMood(effectiveLighting, effectiveBgmMood)}
        camera={currentBeat?.camera}
        weather={effectiveWeather === "none" ? "embers" : effectiveWeather}
      />

      {/* Top Floating Editorial Bar (Zero white chrome block) */}
      <header
        data-tauri-drag-region
        className="relative z-30 flex items-center justify-between px-6 py-3"
      >
        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={() => setDrawerOpen((v) => !v)}
            className="px-3.5 py-1.5 rounded-full bg-[#231F27]/88 hover:bg-[#8E526B]/85 border border-[#C4A265]/48 text-xs font-medium text-[#F5F0E8] transition-colors flex items-center gap-1.5 shadow-[0_4px_14px_rgba(8,6,12,0.35)]"
          >
            <span className="text-[#DFC086]">✦</span>
            <span>篇章目录 ({sessions.length})</span>
          </button>
          <div className="flex items-baseline gap-2.5">
            <h1 className="font-serif text-[15px] font-semibold tracking-wide text-[#DFC086]">
              《妮可冒险谭》
            </h1>
            <span className="text-xs text-[#DDD6DF]/78">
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
                    ? "bg-[#9E3B49]/32 border-[#DFC086]/42 text-[#F5F0E8]"
                    : "bg-[#231F27]/86 border-[#7CC2F0]/40 text-[#7CC2F0]"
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
                  className={`px-2.5 py-1 rounded-full text-[11px] font-medium border transition-colors ${
                    activeSession.flowbackOptIn
                      ? "bg-[#8E526B]/65 border-[#DFC086]/50 text-[#F5F0E8]"
                      : "bg-[#231F27]/84 border-[#C4A265]/32 text-[#DDD6DF]/75"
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
            className="px-3 py-1 rounded-full bg-[#231F27]/86 hover:bg-[#2D2733] border border-[#C4A265]/35 text-xs font-medium text-[#DDD6DF] hover:text-[#DFC086] transition-colors"
          >
            回溯
          </button>
          <button
            type="button"
            onClick={handleCloseWindow}
            className="w-7 h-7 rounded-full bg-[#231F27]/82 hover:bg-[#9E3B49]/85 border border-[#C4A265]/30 text-[#DDD6DF] hover:text-[#F5F0E8] flex items-center justify-center text-xs transition-colors"
            title="关闭妮可冒险谭"
          >
            ✕
          </button>
        </div>
      </header>

      {/* Editorial Toast Notice */}
      {notice && (
        <div className="absolute top-14 left-1/2 -translate-x-1/2 z-50 px-4 py-1.5 rounded-full bg-[#231F27]/95 border border-[#C4A265]/55 text-xs font-medium text-[#DFC086] shadow-xl">
          {notice}
        </div>
      )}

      {/* Drag-and-Drop Overlay for SillyTavern PNG / JPG / WebP / JSON / CHARX */}
      {dragOver && (
        <div className="absolute inset-0 z-50 bg-[#1B1721]/92 backdrop-blur-md border-2 border-dashed border-[#DFC086] m-4 rounded-3xl flex flex-col items-center justify-center gap-2">
          <div className="font-serif text-lg font-semibold text-[#DFC086]">
            松开即可导入酒馆角色卡 (PNG / CHARX / JPEG / WebP / JSON)
          </div>
          <div className="text-xs text-[#DDD6DF]/80">
            自动解压多表情差分立绘、CBS 宏与内置 Lorebook 世界书，默认开启严格记忆隔离
          </div>
        </div>
      )}

      {/* Layer 2: Grounded Theatrical Character Stage with Ambient Twilight Rim Glow */}
      <main className="relative z-10 flex-1 flex items-end justify-center overflow-hidden px-8 pb-0">
        <div
          aria-hidden="true"
          className="pointer-events-none absolute left-1/2 top-[42%] -translate-x-1/2 -translate-y-1/2 w-[380px] h-[380px] rounded-full"
          style={{
            background:
              "radial-gradient(circle, rgba(223,192,134,0.14) 0%, rgba(142,82,107,0.11) 46%, transparent 72%)",
          }}
        />
        <div
          className={`relative flex flex-col items-center justify-end transition-all duration-500 ease-out ${cameraTransformClass(
            currentBeat?.camera,
          )} ${isNarrator ? "brightness-[0.86] opacity-85" : "brightness-100 opacity-100"}`}
        >
          {activeCard?.visualKind === "layered_rig" ? (
            <div className="w-[400px] h-[64vh] max-h-[620px] flex items-end justify-center pointer-events-none translate-y-4">
              <MascotCanvas
                mood={mapTheaterEmotionToMascotMood(currentBeat?.emotion)}
                motionGroup={
                  currentBeat?.motion && currentBeat.motion !== "none"
                    ? currentBeat.motion
                    : "Idle"
                }
                cameraCue={mapTheaterCameraToStageCue(currentBeat?.camera)}
                speechText={currentBeat?.speechText ?? ""}
                mouthSignal={mouthSignalRef.current}
                renderScale={1.5}
                interactionEnabled={false}
                syncRender={false}
              />
            </div>
          ) : activeCard?.visualKind === "portrait_sprites" && spriteSrc ? (
            <img
              src={spriteSrc}
              alt={activeCard.name}
              className={`max-h-[64vh] max-w-[460px] object-contain drop-shadow-[0_24px_46px_rgba(8,6,12,0.72)] transition-all duration-500 ${
                audioPlaying ? "scale-[1.015]" : "scale-100"
              }`}
            />
          ) : avatarSrc ? (
            <div className="relative p-1.5 rounded-3xl bg-gradient-to-b from-[#2D2733]/90 to-[#231F27]/95 shadow-[inset_0_0_0_1px_rgba(196,162,101,0.52),0_24px_56px_rgba(6,4,10,0.68)] ring-1 ring-[#C4A265]/45">
              <img
                src={avatarSrc}
                alt={activeCard?.name ?? "Character"}
                className={`max-h-[54vh] max-w-[380px] object-contain rounded-2xl transition-transform duration-500 ${
                  audioPlaying ? "scale-[1.012]" : "scale-100"
                }`}
              />
            </div>
          ) : (
            <div className="mb-10 w-[290px] rounded-t-full rounded-b-2xl bg-[#231F27]/92 border-2 border-[#C4A265]/65 shadow-[0_20px_50px_rgba(6,4,10,0.62)] flex flex-col items-center justify-center gap-2.5 p-6 text-center">
              <div className="w-12 h-12 rounded-full bg-[#8E526B]/32 border border-[#DFC086] flex items-center justify-center font-serif text-xl text-[#DFC086]">
                ✦
              </div>
              <div className="font-serif text-base font-semibold text-[#F5F0E8]">
                {activeCard?.name ?? "伊蕾娜"}
              </div>
              <div className="font-serif text-xs text-[#DDD6DF]/78 leading-relaxed line-clamp-4">
                {activeCard?.description}
              </div>
            </div>
          )}
        </div>
      </main>

      {/* Layer 4: Dark Obsidian Eyecatch Dialogue Overlay & Quill Composer */}
      <section className="relative z-20 px-6 pb-5 pt-1 max-w-4xl w-full mx-auto flex flex-col gap-2">
        {/* Speaker bar floating cleanly above dialogue card */}
        <div className="flex items-center justify-between gap-2 px-1">
          <div className="flex items-center gap-2">
            <span className="font-serif text-sm font-bold tracking-wide text-[#DFC086]">
              {currentBeat?.speakerId ?? activeCard?.name ?? "旁白"}
            </span>
            <span className={`px-2 py-0.5 rounded-sm text-[10.5px] font-medium border ${emotionMeta.color}`}>
              {emotionMeta.label}
            </span>
            {currentBeats.length > 1 && (
              <span className="font-mono text-[11px] text-[#DDD6DF]/70">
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
              className={`px-2.5 py-1 rounded-full text-[11px] font-medium border transition-colors ${
                voiceOn
                  ? "bg-[#3B66B8]/35 border-[#7CC2F0]/48 text-[#E8F3FF]"
                  : "bg-[#231F27]/85 border-[#C4A265]/28 text-[#DDD6DF]/70"
              }`}
            >
              {voiceOn ? "语音开" : "静音"}
            </button>
            <button
              type="button"
              onClick={() => setAutoPlay((v) => !v)}
              className={`px-2.5 py-1 rounded-full text-[11px] font-medium border transition-colors ${
                autoPlay
                  ? "bg-[#8E526B]/65 border-[#DFC086]/50 text-[#F5F0E8]"
                  : "bg-[#231F27]/85 border-[#C4A265]/28 text-[#DDD6DF]/75"
              }`}
            >
              {autoPlay ? "自动中" : "自动"}
            </button>
            <button
              type="button"
              onClick={handleGenerateCg}
              disabled={cgGenerating || !latestStageTurn}
              className="px-2.5 py-1 rounded-full text-[11px] font-medium bg-[#231F27]/85 hover:bg-[#2D2733] border border-[#C4A265]/34 text-[#DDD6DF] hover:text-[#DFC086] disabled:opacity-45 transition-colors"
            >
              {cgGenerating ? "绘制中…" : "绘制插画"}
            </button>
            {latestStageTurn?.cgPath && (
              <button
                type="button"
                onClick={() => setCgOverlayPath(latestStageTurn.cgPath ?? null)}
                className="px-2.5 py-1 rounded-full text-[11px] font-medium bg-[#9E3B49] border border-[#DFC086]/45 text-[#FAF7F2]"
              >
                查看插画
              </button>
            )}
          </div>
        </div>

        {/* Obsidian Velvet Dialogue Surface */}
        <div
          onClick={advanceBeat}
          className="relative rounded-xl bg-[#231F27]/88 border border-[#C4A265]/42 pl-6 pr-6 py-3.5 shadow-[0_18px_46px_rgba(6,4,10,0.58)] cursor-pointer min-h-[104px] flex flex-col justify-between"
        >
          <div
            aria-hidden="true"
            className="pointer-events-none absolute left-2.5 top-3 bottom-3 w-0.5 rounded-full bg-gradient-to-b from-[#C4A265]/65 via-[#7CC2F0]/45 to-[#C4A265]/65"
          />
          <p className="font-serif text-[16px] leading-[1.86] text-[#F5F0E8] min-h-[52px] whitespace-pre-wrap tracking-[0.015em]">
            {isWaitingFirstStreamBeat
              ? "正在翻开这一页旅途……"
              : currentBeat
                ? (
                  <TheaterTypewriterText
                    text={currentBeat.displayText}
                    beatKey={`${latestStageTurn?.id ?? "none"}:${currentBeat.sequence}`}
                    revealNonce={revealNonce}
                    onDoneChange={setBeatRevealDone}
                  />
                )
                : "写下一句话或一个行动，翻开《妮可冒险谭》的新一页。"}
          </p>

          {currentBeat && beatIndex < currentBeats.length - 1 && (
            <div className="text-right text-[11px] font-medium text-[#DFC086] mt-1">
              点击或按 Space 继续 ▾
            </div>
          )}
        </div>

        {/* Action Sparks */}
        {!sending && latestStageTurn && latestStageTurn.suggestedActions.length > 0 && (
          <div className="flex flex-wrap gap-1.5">
            {latestStageTurn.suggestedActions.map((spark, idx) => (
              <button
                type="button"
                key={`${idx}-${spark}`}
                onClick={() => void handleSend(spark)}
                className="px-3.5 py-1 rounded-full bg-[#231F27]/88 hover:bg-[#8E526B]/75 border border-[#C4A265]/35 hover:border-[#DFC086]/65 text-xs font-medium text-[#F5F0E8] shadow-[0_4px_12px_rgba(6,4,10,0.35)] transition-all"
              >
                ✦ {spark}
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
          className="flex items-center gap-2 rounded-full bg-[#231F27]/92 border border-[#C4A265]/42 px-4 py-1.5 shadow-[0_10px_28px_rgba(6,4,10,0.45)]"
        >
          <svg className="w-4 h-4 text-[#C4A265] shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" aria-hidden="true">
            <path d="M20.24 12.24a6 6 0 0 0-8.49-8.49L5 10.5V19h8.5z" />
            <line x1="16" y1="8" x2="2" y2="22" />
          </svg>
          <input
            type="text"
            value={inputText}
            onChange={(e) => setInputText(e.target.value)}
            disabled={sending || !activeSession}
            placeholder="写下你的台词或行动（例如：*推开旅店的木门* 这场雨下得真久啊……）"
            className="flex-1 px-1 py-1 bg-transparent focus:outline-none text-xs sm:text-sm text-[#F5F0E8] placeholder:text-[#DDD6DF]/48"
          />
          <button
            type="submit"
            disabled={sending || !inputText.trim() || !activeSession}
            className="px-4 py-1 rounded-full bg-[#8E526B] hover:bg-[#9E3B49] border border-[#DFC086]/45 text-[#F5F0E8] text-xs font-serif font-medium disabled:opacity-45 transition-colors"
          >
            {sending ? "续写中…" : "续写篇章"}
          </button>
        </form>
      </section>

      {/* Characters & Chapters Drawer */}
      {drawerOpen && (
        <aside className="absolute inset-y-0 left-0 z-40 w-[360px] bg-[#201C25]/98 backdrop-blur-2xl border-r border-[#C4A265]/42 p-5 flex flex-col gap-4 shadow-[12px_0_40px_rgba(8,6,12,0.55)]">
          <div className="flex items-center justify-between border-b border-[#C4A265]/22 pb-3">
            <h2 className="font-serif text-base font-semibold text-[#DFC086]">冒险谭 · 人物与篇章</h2>
            <button type="button" onClick={() => setDrawerOpen(false)} className="text-[#DDD6DF]/75 hover:text-[#F5F0E8] text-xs font-medium">
              收起 ✕
            </button>
          </div>

          <div>
            <input
              ref={fileInputRef}
              type="file"
              accept=".png,.jpg,.jpeg,.webp,.json,.charx"
              className="hidden"
              onChange={(e) => void handleImportFiles(e.target.files)}
            />
            <button
              type="button"
              onClick={() => fileInputRef.current?.click()}
              className="w-full py-2.5 px-3 rounded-xl border border-dashed border-[#DFC086]/55 bg-[#8E526B]/22 hover:bg-[#8E526B]/36 text-xs font-medium text-[#F5F0E8] transition-colors"
            >
              + 导入酒馆角色卡 (PNG / CHARX / JSON)
            </button>
          </div>

          <div className="flex flex-col gap-2 overflow-y-auto max-h-[46%] pr-1">
            <div className="text-[11px] text-[#C4A265] font-medium tracking-wider">同行人物</div>
            {cards.map((card) => {
              const greetingCount = 1 + (card.alternateGreetings?.length ?? 0);
              const selectedGreetingIdx = greetingSelections[card.id] ?? 0;
              const isEditingVoice = editingVoiceCardId === card.id;
              return (
                <div
                  key={card.id}
                  className="flex flex-col gap-2 px-3 py-2.5 rounded-xl bg-[#2A2430]/85 border border-[#C4A265]/26"
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="min-w-0 pr-1">
                      <div className="font-serif text-xs font-semibold text-[#F5F0E8] truncate">{card.name}</div>
                      <div className="text-[10.5px] text-[#7CC2F0] mt-0.5">
                        {card.memoryScope === "companion_shared" ? "主伴侣" : "隔离卡"} ·{" "}
                        {card.visualKind === "layered_rig"
                          ? "2.5D立绘"
                          : card.visualKind === "portrait_sprites"
                            ? `差分×${Object.keys(card.expressionSprites ?? {}).length}`
                            : "单图卡"}{" "}
                        · 世界书 {card.lorebook.length}
                      </div>
                    </div>
                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        type="button"
                        onClick={() => {
                          if (isEditingVoice) {
                            setEditingVoiceCardId(null);
                          } else {
                            setEditingVoiceCardId(card.id);
                            setVoiceDraftMode(
                              card.voiceBinding?.provider === "gpt-sovits-v5turbo"
                                ? "gpt-sovits-v5turbo"
                                : "default",
                            );
                            setVoiceDraftModel(card.voiceBinding?.model ?? "");
                            setVoiceDraftLang(card.voiceBinding?.language ?? "ja");
                            setVoiceDraftRefAudio(card.voiceBinding?.refAudioPath ?? "");
                          }
                        }}
                        className="px-2 py-1 rounded-lg bg-[#1A1620] hover:bg-[#2E2736] border border-[#C4A265]/30 text-[10.5px] font-medium text-[#DDD6DF]"
                      >
                        声线
                      </button>
                      <button
                        type="button"
                        onClick={async () => {
                          const created = await theaterApi.createSession(
                            card.id,
                            undefined,
                            selectedGreetingIdx > 0 ? selectedGreetingIdx : undefined,
                          );
                          setStreamingTurn(null);
                          setLiveAtmosphere(null);
                          setActiveSession(created);
                          setBeatIndex(0);
                          const state = await theaterApi.getState();
                          setSessions(state.sessions);
                          setDrawerOpen(false);
                        }}
                        className="px-2.5 py-1 rounded-lg bg-[#9E3B49] hover:bg-[#B24453] text-[11px] font-medium text-[#FAF7F2]"
                      >
                        新开一篇
                      </button>
                    </div>
                  </div>

                  {greetingCount > 1 && (
                    <div className="flex items-center justify-between text-[10.5px] text-[#DDD6DF]/75 pt-1 border-t border-[#C4A265]/20">
                      <span>开场白版本：{selectedGreetingIdx + 1} / {greetingCount}</span>
                      <button
                        type="button"
                        onClick={() =>
                          setGreetingSelections((prev) => ({
                            ...prev,
                            [card.id]: (selectedGreetingIdx + 1) % greetingCount,
                          }))
                        }
                        className="text-[#DFC086] hover:underline font-medium"
                      >
                        切换开场白
                      </button>
                    </div>
                  )}

                  {isEditingVoice && (
                    <div className="flex flex-col gap-1.5 pt-2 border-t border-[#C4A265]/24 text-[11px]">
                      <div className="flex items-center gap-1.5">
                        <select
                          value={voiceDraftMode}
                          onChange={(e) =>
                            setVoiceDraftMode(e.target.value as "default" | "gpt-sovits-v5turbo")
                          }
                          className="flex-1 px-2 py-1 rounded-lg bg-[#17141C] border border-[#C4A265]/35 text-[#F5F0E8]"
                        >
                          <option value="default">跟随当前伴侣主声擎</option>
                          <option value="gpt-sovits-v5turbo">GPT-SoVITS V5Turbo 专属音色</option>
                        </select>
                        <select
                          value={voiceDraftLang}
                          onChange={(e) => setVoiceDraftLang(e.target.value)}
                          className="px-2 py-1 rounded-lg bg-[#17141C] border border-[#C4A265]/35 text-[#F5F0E8]"
                        >
                          <option value="ja">日语</option>
                          <option value="zh">中文</option>
                          <option value="en">英文</option>
                        </select>
                      </div>
                      {voiceDraftMode === "gpt-sovits-v5turbo" && (
                        <input
                          type="text"
                          value={voiceDraftModel}
                          onChange={(e) => setVoiceDraftModel(e.target.value)}
                          placeholder="模型权重名（如 Fran / Saya）"
                          className="px-2.5 py-1 rounded-lg bg-[#17141C] border border-[#C4A265]/35 text-[#F5F0E8] placeholder:text-[#DDD6DF]/45"
                        />
                      )}
                      <input
                        type="text"
                        value={voiceDraftRefAudio}
                        onChange={(e) => setVoiceDraftRefAudio(e.target.value)}
                        placeholder="参考音频路径（Data/Theater/Voices/xxx.wav）"
                        className="px-2.5 py-1 rounded-lg bg-[#17141C] border border-[#C4A265]/35 text-[#F5F0E8] placeholder:text-[#DDD6DF]/45"
                      />
                      <div className="flex justify-end gap-1.5 mt-0.5">
                        <button
                          type="button"
                          onClick={() => setEditingVoiceCardId(null)}
                          className="px-2.5 py-1 rounded-lg bg-[#2D2733] text-[#DDD6DF]"
                        >
                          取消
                        </button>
                        <button
                          type="button"
                          onClick={() => void handleSaveCardVoice(card.id)}
                          className="px-2.5 py-1 rounded-lg bg-[#C4A265] text-[#231F27] font-medium"
                        >
                          保存声线
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              );
            })}
          </div>

          <div className="flex flex-col gap-1.5 flex-1 overflow-y-auto">
            <div className="text-[11px] text-[#C4A265] font-medium tracking-wider">篇章存档</div>
            {sessions.map((s) => (
              <button
                type="button"
                key={s.id}
                onClick={async () => {
                  const loaded = await theaterApi.getSession(s.id);
                  setStreamingTurn(null);
                  setLiveAtmosphere(null);
                  setActiveSession(loaded);
                  setBeatIndex(0);
                  setDrawerOpen(false);
                }}
                className={`text-left px-3 py-2.5 rounded-xl border transition-colors ${
                  activeSession?.id === s.id
                    ? "bg-[#8E526B]/34 border-[#DFC086]/65"
                    : "bg-[#2A2430]/72 border-[#C4A265]/22 hover:bg-[#322B3A]"
                }`}
              >
                <div className="font-serif text-xs font-semibold text-[#F5F0E8] truncate">{s.title}</div>
                <div className="text-[10.5px] text-[#DDD6DF]/72 mt-0.5">
                  共 {s.turnCount} 幕 · {s.memoryScope === "companion_shared" ? "共享记忆" : "记忆隔离"}
                </div>
              </button>
            ))}
          </div>
        </aside>
      )}

      {/* Backlog & Branch Rewind Drawer */}
      {backlogOpen && activeSession && (
        <aside className="absolute inset-y-0 right-0 z-40 w-[380px] bg-[#201C25]/98 backdrop-blur-2xl border-l border-[#C4A265]/42 p-5 flex flex-col gap-3 shadow-[-12px_0_40px_rgba(8,6,12,0.55)]">
          <div className="flex items-center justify-between border-b border-[#C4A265]/22 pb-3">
            <h2 className="font-serif text-base font-semibold text-[#DFC086]">篇章回溯与分支</h2>
            <button type="button" onClick={() => setBacklogOpen(false)} className="text-[#DDD6DF]/75 hover:text-[#F5F0E8] text-xs font-medium">
              关闭 ✕
            </button>
          </div>
          <div className="flex-1 overflow-y-auto flex flex-col gap-2.5 pr-1">
            {activeSession.turns.map((turn, index) => (
              <div
                key={turn.id}
                className="p-3.5 rounded-xl bg-[#2A2430]/85 border border-[#C4A265]/26 flex flex-col gap-1.5"
              >
                <div className="flex items-center justify-between text-[11px] text-[#DDD6DF]/72">
                  <span>第 {index + 1} 幕 · {turn.role === "user" ? "你的行动" : "旅途叙事"}</span>
                  <button
                    type="button"
                    onClick={() => void handleRewind(index + 1)}
                    className="text-[#DFC086] font-medium hover:underline"
                  >
                    回溯到此
                  </button>
                </div>
                {turn.userInput ? (
                  <p className="text-xs text-[#F5F0E8]/90">{turn.userInput}</p>
                ) : (
                  turn.beats.map((b) => (
                    <p key={b.sequence} className="font-serif text-xs text-[#F5F0E8] leading-relaxed">
                      <span className="font-sans font-semibold text-[#DFC086]">{b.speakerId}：</span>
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
          className="absolute inset-0 z-50 bg-[#17131C]/90 backdrop-blur-md flex flex-col items-center justify-center p-8 cursor-pointer"
        >
          <img
            src={convertFileSrc(cgOverlayPath)}
            alt="Event CG"
            className="max-w-full max-h-[82vh] rounded-2xl shadow-2xl border border-[#C4A265]/55"
          />
          <span className="mt-3 text-xs text-[#DFC086]">点击任意处返回《妮可冒险谭》</span>
        </div>
      )}
    </div>
  );
}
