import { useCallback, useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { commandBus } from "../../../Service/commandBus";
import {
  DEFAULT_INDEXTTS25_EMOTION_PRESETS,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterTtsVoicesResponse,
  type TheaterVoiceBinding,
} from "../../../Service/theaterApi";
import { theaterAmbientAudio } from "../theaterAmbientAudio";
import {
  extractSelectionReadingSegments,
  extractTheaterReadingSegments,
  type TheaterReadingScope,
  type TheaterReadingSegment,
} from "../theaterReadingSegments";
import { resolveSegmentSpeakerVoice } from "../theaterVoiceCasting";

export type TheaterReaderStatus = "idle" | "loading" | "playing" | "paused";
export type TheaterReaderEngineMode = "dual" | "kokoro" | "indextts25";

const THEATER_READER_SPEEDS = [0.85, 1.0, 1.15, 1.3] as const;

const READER_PREFS_STORAGE_KEY = "elaina_theater_reader_prefs_v1";
const PREFETCH_CACHE_MAX = 48;
const PREVIEW_SAMPLE_TEXT = "夜风轻轻拂过，欢迎来到妮可冒险谭。";
const DEFAULT_GENTLE_PRESET = DEFAULT_INDEXTTS25_EMOTION_PRESETS[1] ?? {
  id: "gentle",
  label: "温柔轻语",
  emoAlpha: 0.65,
  emoVector: [0.15, 0, 0, 0, 0, 0.1, 0, 0.65],
};

interface PersistedReaderPrefs {
  scope: TheaterReadingScope;
  speed: number;
  narratorVoice: string;
  dialogueVoice: string;
  autoReadNewTurn: boolean;
  hasCustomVoices?: boolean;
  engineMode: TheaterReaderEngineMode;
  indexRefAudioPath: string;
  indexEmoPresetId: string;
  indexEmoAlpha: number;
  indexEmoVector: number[];
}

const DEFAULT_PREFS: PersistedReaderPrefs = {
  scope: "all",
  speed: 1.0,
  narratorVoice: "zf_001",
  dialogueVoice: "zf_003",
  autoReadNewTurn: false,
  hasCustomVoices: false,
  engineMode: "dual",
  indexRefAudioPath: "",
  indexEmoPresetId: DEFAULT_GENTLE_PRESET.id,
  indexEmoAlpha: DEFAULT_GENTLE_PRESET.emoAlpha,
  indexEmoVector: [...DEFAULT_GENTLE_PRESET.emoVector],
};

function sanitizeEmoVector(raw: unknown): number[] {
  if (!Array.isArray(raw) || raw.length !== 8) {
    return [...DEFAULT_GENTLE_PRESET.emoVector];
  }
  return raw.map((v) => {
    const num = typeof v === "number" && Number.isFinite(v) ? v : 0;
    return Math.min(1, Math.max(0, Number(num.toFixed(2))));
  });
}

function loadReaderPrefs(): PersistedReaderPrefs {
  try {
    const raw = localStorage.getItem(READER_PREFS_STORAGE_KEY);
    if (!raw) return DEFAULT_PREFS;
    const parsed = JSON.parse(raw) as Partial<PersistedReaderPrefs>;
    const speed =
      typeof parsed.speed === "number" && Number.isFinite(parsed.speed)
        ? Math.min(1.6, Math.max(0.6, parsed.speed))
        : DEFAULT_PREFS.speed;
    const engineMode: TheaterReaderEngineMode =
      parsed.engineMode === "kokoro" || parsed.engineMode === "indextts25" || parsed.engineMode === "dual"
        ? parsed.engineMode
        : DEFAULT_PREFS.engineMode;
    const emoAlpha =
      typeof parsed.indexEmoAlpha === "number" && Number.isFinite(parsed.indexEmoAlpha)
        ? Math.min(1, Math.max(0, Number(parsed.indexEmoAlpha.toFixed(2))))
        : DEFAULT_PREFS.indexEmoAlpha;
    return {
      scope: parsed.scope === "dialogue" ? "dialogue" : "all",
      speed,
      narratorVoice:
        typeof parsed.narratorVoice === "string" && parsed.narratorVoice.trim()
          ? parsed.narratorVoice.trim()
          : DEFAULT_PREFS.narratorVoice,
      dialogueVoice:
        typeof parsed.dialogueVoice === "string" && parsed.dialogueVoice.trim()
          ? parsed.dialogueVoice.trim()
          : DEFAULT_PREFS.dialogueVoice,
      autoReadNewTurn: Boolean(parsed.autoReadNewTurn),
      hasCustomVoices: Boolean(parsed.hasCustomVoices),
      engineMode,
      indexRefAudioPath:
        typeof parsed.indexRefAudioPath === "string" ? parsed.indexRefAudioPath.trim() : "",
      indexEmoPresetId:
        typeof parsed.indexEmoPresetId === "string" && parsed.indexEmoPresetId.trim()
          ? parsed.indexEmoPresetId.trim()
          : DEFAULT_PREFS.indexEmoPresetId,
      indexEmoAlpha: emoAlpha,
      indexEmoVector: sanitizeEmoVector(parsed.indexEmoVector),
    };
  } catch {
    return DEFAULT_PREFS;
  }
}

function saveReaderPrefs(prefs: PersistedReaderPrefs) {
  try {
    localStorage.setItem(READER_PREFS_STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // ignore storage errors
  }
}

export function resolveAudioSrc(wavPath: string): string {
  const trimmed = wavPath.trim();
  if (
    trimmed.startsWith("data:") ||
    trimmed.startsWith("blob:") ||
    trimmed.startsWith("http://") ||
    trimmed.startsWith("https://")
  ) {
    return trimmed;
  }
  return convertFileSrc(trimmed);
}

export interface UseTheaterReaderParams {
  pageParagraphs: string[];
  activeCard: TheaterCharacterCard | null;
  pageIdentityKey: string;
  sending: boolean;
  isLiveStreamingTurn: boolean;
  manuscriptScrollRef: React.RefObject<HTMLDivElement | null>;
  onBeforeStartPlayback?: () => void;
  onNotice: (msg: string) => void;
  onRemoteTtsUnavailable?: () => void;
  speakerVoiceMap?: Record<string, string>;
  userName?: string;
  charName?: string;
  multiSpeakerEnabled?: boolean;
  guestCardVoices?: Record<string, TheaterVoiceBinding | null>;
}

export interface TheaterReaderController {
  status: TheaterReaderStatus;
  segments: TheaterReadingSegment[];
  currentIndex: number;
  activeSegment: TheaterReadingSegment | null;
  activeSpeaker: string | null;
  activeParagraphIndex: number | null;
  multiSpeakerEnabled: boolean;
  isSelectionMode: boolean;
  scope: TheaterReadingScope;
  speed: number;
  narratorVoice: string;
  dialogueVoice: string;
  autoReadNewTurn: boolean;
  engineMode: TheaterReaderEngineMode;
  effectiveEngineMode: TheaterReaderEngineMode;
  indexReady: boolean;
  indexRefAudioPath: string;
  effectiveIndexRefAudioPath: string;
  cardBoundRefAudioPath: string | null;
  indexEmoPresetId: string;
  indexEmoAlpha: number;
  indexEmoVector: number[];
  voicesInfo: TheaterTtsVoicesResponse | null;
  loadingVoices: boolean;
  previewingVoice: string | null;
  ensureVoicesLoaded: () => Promise<TheaterTtsVoicesResponse | null>;
  resetVoicesCache: () => void;
  startPage: () => void;
  startFromParagraph: (paragraphIndex: number) => void;
  speakSelection: (text: string) => void;
  togglePlayPause: () => void;
  nextSegment: () => void;
  prevSegment: () => void;
  stop: () => void;
  setScope: (nextScope: TheaterReadingScope) => void;
  cycleSpeed: () => void;
  setSpeed: (nextSpeed: number) => void;
  setNarratorVoice: (voiceExpr: string) => void;
  setDialogueVoice: (voiceExpr: string) => void;
  setAutoReadNewTurn: (enabled: boolean) => void;
  setEngineMode: (mode: TheaterReaderEngineMode) => void;
  setIndexRefAudioPath: (path: string) => void;
  selectIndexEmoPreset: (presetId: string, emoAlpha: number, emoVector: number[]) => void;
  setIndexEmoAlpha: (alpha: number) => void;
  setIndexEmoDim: (dimIndex: number, value: number) => void;
  previewVoice: (voiceExpr: string) => void;
  previewIndexTts: () => void;
}

/**
 * Dual-track lookahead prefetching narrative audio reader for Theater.
 * - Zero mount cost: voice catalog (`kokoro-zh-native` + `indextts25-native`) is fetched lazily on first interaction.
 * - Dual mode (`"dual"`): Narration runs on Kokoro CPU (0 VRAM, lookahead-2), Dialogue runs on IndexTTS-2.5 CUDA
 *   (cloned reference voice + 8-dim emotion steering, lookahead-1 so CUDA work stays serial without VRAM spikes).
 * - Enforces generation-ID cancellation & Theater audio lease hygiene.
 */
export function useTheaterReader({
  pageParagraphs,
  activeCard,
  pageIdentityKey,
  sending,
  isLiveStreamingTurn,
  manuscriptScrollRef,
  onBeforeStartPlayback,
  onNotice,
  onRemoteTtsUnavailable,
  speakerVoiceMap,
  userName,
  charName,
  multiSpeakerEnabled,
  guestCardVoices,
}: UseTheaterReaderParams): TheaterReaderController {
  const [prefs, setPrefs] = useState<PersistedReaderPrefs>(() => loadReaderPrefs());
  const [status, setStatus] = useState<TheaterReaderStatus>("idle");
  const [segments, setSegments] = useState<TheaterReadingSegment[]>([]);
  const [currentIndex, setCurrentIndex] = useState(0);
  const [isSelectionMode, setIsSelectionMode] = useState(false);
  const [voicesInfo, setVoicesInfo] = useState<TheaterTtsVoicesResponse | null>(null);
  const [loadingVoices, setLoadingVoices] = useState(false);
  const [previewingVoice, setPreviewingVoice] = useState<string | null>(null);

  const prefsRef = useRef(prefs);
  prefsRef.current = prefs;
  const voicesInfoRef = useRef(voicesInfo);
  voicesInfoRef.current = voicesInfo;
  const segmentsRef = useRef(segments);
  segmentsRef.current = segments;
  const currentIndexRef = useRef(currentIndex);
  currentIndexRef.current = currentIndex;
  const statusRef = useRef(status);
  statusRef.current = status;
  const isSelectionModeRef = useRef(isSelectionMode);
  isSelectionModeRef.current = isSelectionMode;
  const pageParagraphsRef = useRef(pageParagraphs);
  pageParagraphsRef.current = pageParagraphs;
  const activeCardRef = useRef(activeCard);
  activeCardRef.current = activeCard;
  const onNoticeRef = useRef(onNotice);
  onNoticeRef.current = onNotice;
  const onBeforeStartRef = useRef(onBeforeStartPlayback);
  onBeforeStartRef.current = onBeforeStartPlayback;
  const onRemoteTtsUnavailableRef = useRef(onRemoteTtsUnavailable);
  onRemoteTtsUnavailableRef.current = onRemoteTtsUnavailable;
  const speakerVoiceMapRef = useRef(speakerVoiceMap);
  speakerVoiceMapRef.current = speakerVoiceMap;
  const userNameRef = useRef(userName);
  userNameRef.current = userName;
  const charNameRef = useRef(charName);
  charNameRef.current = charName;
  const multiSpeakerEnabledRef = useRef(Boolean(multiSpeakerEnabled));
  multiSpeakerEnabledRef.current = Boolean(multiSpeakerEnabled);
  const guestCardVoicesRef = useRef(guestCardVoices);
  guestCardVoicesRef.current = guestCardVoices;

  const generationIdRef = useRef(0);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const activeAudioBaseSpeedRef = useRef<number>(1.0);
  const preloadedAudioSpeedRef = useRef<number>(1.0);
  const consecutiveFailuresRef = useRef<number>(0);
  const preloadedAudioRef = useRef<{
    segId: string;
    wavPath: string;
    audio: HTMLAudioElement;
  } | null>(null);
  const previewAudioRef = useRef<HTMLAudioElement | null>(null);
  const previewTokenRef = useRef(0);
  const previewLeaseTokenRef = useRef<number | null>(null);
  const leaseTokenRef = useRef<number | null>(null);
  const prefetchCacheRef = useRef<Map<string, Promise<string | null>>>(new Map());
  const gpuPrefetchRunningRef = useRef(false);
  const gpuPrefetchPendingRef = useRef<{
    fromIndex: number;
    genId: number;
    segList: TheaterReadingSegment[];
  } | null>(null);
  const activeGpuPromiseRef = useRef<Promise<unknown> | null>(null);
  const voicesLoadedRef = useRef(false);
  const voicesPromiseRef = useRef<Promise<TheaterTtsVoicesResponse | null> | null>(null);
  const prevPageIdentityRef = useRef(pageIdentityKey);
  const prevSendingRef = useRef(sending);

  const updatePrefs = useCallback((patch: Partial<PersistedReaderPrefs>) => {
    setPrefs((prev) => {
      const next = { ...prev, ...patch };
      prefsRef.current = next;
      saveReaderPrefs(next);
      return next;
    });
  }, []);

  const releaseLease = useCallback(() => {
    const token = leaseTokenRef.current;
    if (token !== null) {
      leaseTokenRef.current = null;
      void theaterApi.releaseAudioLease(token).catch(() => {});
    }
  }, []);

  const releasePreviewLease = useCallback(() => {
    const token = previewLeaseTokenRef.current;
    if (token !== null) {
      previewLeaseTokenRef.current = null;
      if (leaseTokenRef.current === null) {
        void theaterApi.releaseAudioLease(token).catch(() => {});
      }
    }
  }, []);

  const stopPreviewAudio = useCallback(() => {
    previewTokenRef.current += 1;
    const preview = previewAudioRef.current;
    if (preview) {
      preview.onended = null;
      preview.onerror = null;
      preview.pause();
      preview.src = "";
      previewAudioRef.current = null;
    }
    releasePreviewLease();
    setPreviewingVoice(null);
  }, [releasePreviewLease]);

  const clearPreloadedAudio = useCallback(() => {
    const pre = preloadedAudioRef.current;
    if (pre) {
      pre.audio.onended = null;
      pre.audio.onerror = null;
      pre.audio.pause();
      pre.audio.src = "";
      preloadedAudioRef.current = null;
    }
  }, []);

  const stopAudioElement = useCallback(() => {
    const audio = audioRef.current;
    if (audio) {
      audio.onended = null;
      audio.onerror = null;
      audio.pause();
      audio.src = "";
      audioRef.current = null;
    }
  }, []);

  const stop = useCallback(() => {
    generationIdRef.current += 1;
    consecutiveFailuresRef.current = 0;
    gpuPrefetchPendingRef.current = null;
    stopAudioElement();
    clearPreloadedAudio();
    stopPreviewAudio();
    releaseLease();
    theaterAmbientAudio.setDucked(false);
    setStatus("idle");
    setSegments([]);
    setCurrentIndex(0);
    setIsSelectionMode(false);
  }, [clearPreloadedAudio, releaseLease, stopAudioElement, stopPreviewAudio]);

  const resetVoicesCache = useCallback(() => {
    voicesLoadedRef.current = false;
    voicesInfoRef.current = null;
    voicesPromiseRef.current = null;
    prefetchCacheRef.current.clear();
    setVoicesInfo(null);
  }, []);

  const ensureVoicesLoaded = useCallback(async (): Promise<TheaterTtsVoicesResponse | null> => {
    if (voicesLoadedRef.current) return voicesInfoRef.current;
    if (voicesPromiseRef.current) return voicesPromiseRef.current;
    setLoadingVoices(true);
    const req = theaterApi
      .getTtsVoices()
      .then((res) => {
        if (res.remoteProxy && res.pcOnline === false) {
          voicesLoadedRef.current = false;
          voicesInfoRef.current = res;
          setVoicesInfo(res);
          onRemoteTtsUnavailableRef.current?.();
          return res;
        }
        voicesLoadedRef.current = true;
        voicesInfoRef.current = res;
        setVoicesInfo(res);
        const patch: Partial<PersistedReaderPrefs> = {};
        if (!prefsRef.current.hasCustomVoices) {
          patch.narratorVoice = res.defaultNarratorVoice || prefsRef.current.narratorVoice;
          patch.dialogueVoice = res.defaultDialogueVoice || prefsRef.current.dialogueVoice;
        }
        if (!prefsRef.current.indexRefAudioPath && res.indexTts25?.defaultRefAudioPath) {
          patch.indexRefAudioPath = res.indexTts25.defaultRefAudioPath;
        }
        if (Object.keys(patch).length > 0) {
          updatePrefs(patch);
        }
        return res;
      })
      .catch(() => null)
      .finally(() => {
        setLoadingVoices(false);
        voicesPromiseRef.current = null;
      });
    voicesPromiseRef.current = req;
    return req;
  }, [updatePrefs]);

  const resolveEffectiveEngineMode = useCallback((): TheaterReaderEngineMode => {
    const p = prefsRef.current;
    if (p.engineMode === "kokoro") return "kokoro";
    const ready = Boolean(voicesInfoRef.current?.indexTts25?.ready);
    if (!ready) return "kokoro";
    return p.engineMode;
  }, []);

  const resolveEffectiveIndexRefAudio = useCallback((): string | undefined => {
    const cardRef = activeCardRef.current?.voiceBinding?.refAudioPath?.trim();
    if (cardRef) return cardRef;
    const savedRef = prefsRef.current.indexRefAudioPath.trim();
    if (savedRef) return savedRef;
    const defaultRef = voicesInfoRef.current?.indexTts25?.defaultRefAudioPath?.trim();
    if (defaultRef) return defaultRef;
    const sampleRef = voicesInfoRef.current?.indexTts25?.sampleRefAudios?.[0]?.path?.trim();
    return sampleRef || undefined;
  }, []);

  const buildTtsRequestForSegment = useCallback(
    (seg: TheaterReadingSegment) => {
      const p = prefsRef.current;
      const paragraphText =
        seg.paragraphIndex >= 0 ? pageParagraphsRef.current[seg.paragraphIndex] : undefined;
      const prevParagraphText =
        seg.paragraphIndex > 0 ? pageParagraphsRef.current[seg.paragraphIndex - 1] : undefined;

      const resolved = resolveSegmentSpeakerVoice({
        segment: seg,
        paragraphText,
        prevParagraphText,
        charName: charNameRef.current ?? activeCardRef.current?.name ?? null,
        charVoiceBinding: activeCardRef.current?.voiceBinding ?? null,
        userName: userNameRef.current ?? null,
        speakerVoiceMap: speakerVoiceMapRef.current ?? null,
        guestCardVoices: guestCardVoicesRef.current ?? null,
        narratorVoice: p.narratorVoice,
        dialogueVoice: p.dialogueVoice,
        effectiveEngineMode: resolveEffectiveEngineMode(),
        effectiveIndexRefAudioPath: resolveEffectiveIndexRefAudio(),
        multiSpeakerEnabled: multiSpeakerEnabledRef.current,
        availableKokoroVoices: voicesInfoRef.current?.voices,
      });

      if (resolved.action === "mute") {
        return {
          muted: true as const,
          speaker: resolved.speaker,
          text: seg.text,
          mood: "gentle",
          language: "zh",
          provider: "__mute__",
          model: undefined as string | undefined,
          refAudioPath: undefined as string | undefined,
          style: undefined as string | undefined,
          speed: p.speed,
          emoVector: undefined as number[] | undefined,
          emoAlpha: undefined as number | undefined,
        };
      }

      return {
        muted: false as const,
        speaker: resolved.speaker,
        text: seg.text,
        mood: "gentle",
        language: resolved.language,
        provider: resolved.provider,
        model: resolved.model,
        refAudioPath: resolved.refAudioPath,
        style: resolved.style,
        speed: p.speed,
        emoVector: resolved.useIndexEmotion ? p.indexEmoVector : (undefined as number[] | undefined),
        emoAlpha: resolved.useIndexEmotion ? p.indexEmoAlpha : (undefined as number | undefined),
      };
    },
    [resolveEffectiveEngineMode, resolveEffectiveIndexRefAudio],
  );

  const buildPrefetchKey = useCallback(
    (req: ReturnType<typeof buildTtsRequestForSegment>) => {
      const emoKey = req.emoVector ? `${req.emoAlpha ?? 0}:${req.emoVector.join(",")}` : "";
      return `${req.provider}|${req.model ?? ""}|${req.refAudioPath ?? ""}|${emoKey}|${req.language}|${req.speed}|${req.style ?? ""}|${req.text}`;
    },
    [],
  );

  const prefetchSegment = useCallback(
    (seg: TheaterReadingSegment | undefined): Promise<string | null> => {
      if (!seg || !seg.text.trim()) return Promise.resolve(null);
      const req = buildTtsRequestForSegment(seg);
      if (req.muted) return Promise.resolve(null);
      const key = buildPrefetchKey(req);
      const cached = prefetchCacheRef.current.get(key);
      if (cached) return cached;

      const isGpu = req.provider === "indextts25-native";
      const promise = commandBus
        .prepareCachedSpeech(req.text, req.mood, req.language, {
          provider: req.provider,
          model: req.model,
          refAudioPath: req.refAudioPath,
          style: req.style,
          speed: req.speed,
          emoVector: req.emoVector,
          emoAlpha: req.emoAlpha,
        })
        .then((res) => (res && typeof res.wav_path === "string" && res.wav_path ? res.wav_path : null))
        .catch(() => {
          prefetchCacheRef.current.delete(key);
          return null;
        });

      if (isGpu) {
        const tracked = promise.finally(() => {
          if (activeGpuPromiseRef.current === tracked) {
            activeGpuPromiseRef.current = null;
          }
        });
        activeGpuPromiseRef.current = tracked;
      }

      prefetchCacheRef.current.set(key, promise);
      if (prefetchCacheRef.current.size > PREFETCH_CACHE_MAX) {
        const oldestKey = prefetchCacheRef.current.keys().next().value;
        if (oldestKey !== undefined) {
          prefetchCacheRef.current.delete(oldestKey);
        }
      }
      return promise;
    },
    [buildPrefetchKey, buildTtsRequestForSegment],
  );

  const preloadStandbyAudio = useCallback(
    (segId: string, wavPath: string, genId: number, expectedCurrentIdx: number) => {
      if (genId !== generationIdRef.current) return;
      if (currentIndexRef.current !== expectedCurrentIdx) return;
      if (
        preloadedAudioRef.current &&
        preloadedAudioRef.current.segId === segId &&
        preloadedAudioRef.current.wavPath === wavPath
      ) {
        return;
      }
      clearPreloadedAudio();
      const nextAudio = new Audio(resolveAudioSrc(wavPath));
      nextAudio.crossOrigin = "anonymous";
      nextAudio.preload = "auto";
      if (typeof nextAudio.load === "function") {
        nextAudio.load();
      }
      preloadedAudioSpeedRef.current = prefsRef.current.speed;
      preloadedAudioRef.current = { segId, wavPath, audio: nextAudio };
    },
    [clearPreloadedAudio],
  );

  /**
   * Independent strictly-serial background GPU prefetch queue:
   * scans ahead up to 6 segments and warms up to 3 upcoming `indextts25-native` segments
   * one-at-a-time while Kokoro CPU plays narration, aborting immediately on genId change.
   */
  const pumpGpuPrefetchQueue = useCallback(
    (fromIndex: number, genId: number, segList: TheaterReadingSegment[]) => {
      if (genId !== generationIdRef.current) return;
      if (gpuPrefetchRunningRef.current) {
        gpuPrefetchPendingRef.current = { fromIndex, genId, segList };
        return;
      }
      gpuPrefetchRunningRef.current = true;

      void (async () => {
        try {
          let curFrom = fromIndex;
          let curGen = genId;
          let curList = segList;
          while (curGen === generationIdRef.current) {
            const scanEnd = Math.min(curList.length, curFrom + 7);
            const candidates: Array<{ idx: number; seg: TheaterReadingSegment }> = [];
            for (let i = curFrom + 1; i < scanEnd && candidates.length < 3; i++) {
              const seg = curList[i];
              if (!seg) continue;
              const req = buildTtsRequestForSegment(seg);
              if (req.muted || req.provider !== "indextts25-native") continue;
              const key = buildPrefetchKey(req);
              if (prefetchCacheRef.current.has(key)) continue;
              candidates.push({ idx: i, seg });
            }

            for (const item of candidates) {
              if (curGen !== generationIdRef.current) break;
              if (activeGpuPromiseRef.current) {
                await activeGpuPromiseRef.current.catch(() => {});
                if (curGen !== generationIdRef.current) break;
              }
              const wavPath = await prefetchSegment(item.seg);
              if (curGen !== generationIdRef.current) break;
              // If this newly warmed GPU segment is immediately next, eagerly preload its standby <audio>
              if (wavPath && item.idx === currentIndexRef.current + 1) {
                preloadStandbyAudio(item.seg.id, wavPath, curGen, currentIndexRef.current);
              }
            }

            const pending = gpuPrefetchPendingRef.current;
            gpuPrefetchPendingRef.current = null;
            if (!pending || pending.genId !== generationIdRef.current) break;
            curFrom = pending.fromIndex;
            curGen = pending.genId;
            curList = pending.segList;
          }
        } finally {
          gpuPrefetchRunningRef.current = false;
          const leftover = gpuPrefetchPendingRef.current;
          gpuPrefetchPendingRef.current = null;
          if (leftover && leftover.genId === generationIdRef.current) {
            pumpGpuPrefetchQueue(leftover.fromIndex, leftover.genId, leftover.segList);
          }
        }
      })();
    },
    [buildPrefetchKey, buildTtsRequestForSegment, prefetchSegment, preloadStandbyAudio],
  );

  const playSegmentAt = useCallback(
    async (index: number, genId: number, segList: TheaterReadingSegment[]) => {
      if (genId !== generationIdRef.current) return;
      if (index < 0 || index >= segList.length) {
        if (genId === generationIdRef.current) {
          stop();
        }
        return;
      }

      stopAudioElement();
      setCurrentIndex(index);
      currentIndexRef.current = index;
      setStatus("loading");

      // Ensure voice & IndexTTS-2.5 readiness metadata is loaded before dispatching segment 0
      if (!voicesLoadedRef.current) {
        await ensureVoicesLoaded();
        if (genId !== generationIdRef.current) return;
      }

      const curSeg = segList[index];
      const nextSeg = segList[index + 1];
      const curReq = buildTtsRequestForSegment(curSeg);
      if (curReq.muted) {
        void playSegmentAt(index + 1, genId, segList);
        return;
      }
      const curIsIndex = curReq.provider === "indextts25-native";

      // If curSeg is an uncached GPU segment and an earlier GPU synthesis is still settling, wait so GPU stays strictly serial
      if (
        curIsIndex &&
        !prefetchCacheRef.current.has(buildPrefetchKey(curReq)) &&
        activeGpuPromiseRef.current
      ) {
        await activeGpuPromiseRef.current.catch(() => {});
        if (genId !== generationIdRef.current) return;
      }

      const currentPromise = prefetchSegment(curSeg);

      // Independent CPU lookahead-2 (Kokoro CPU segments only, never blocking or duplicating GPU)
      let cpuWarmed = 0;
      for (let i = index + 1; i < segList.length && cpuWarmed < 2; i++) {
        const cand = segList[i];
        if (!cand) continue;
        const candReq = buildTtsRequestForSegment(cand);
        if (!candReq.muted && candReq.provider !== "indextts25-native") {
          void prefetchSegment(cand);
          cpuWarmed += 1;
        }
      }

      // When current segment is CPU, kick off background serial GPU prefetch IMMEDIATELY in parallel!
      if (!curIsIndex) {
        pumpGpuPrefetchQueue(index, genId, segList);
      }

      let wavPath = await currentPromise;
      if (genId !== generationIdRef.current) return;

      // Single-segment fallback: if IndexTTS-2.5 GPU failed, retry with Kokoro CPU before skipping
      if (!wavPath && curIsIndex) {
        const p = prefsRef.current;
        const fallbackVoice = curSeg.kind === "dialogue" ? p.dialogueVoice : p.narratorVoice;
        wavPath = await commandBus
          .prepareCachedSpeech(curSeg.text, "gentle", "zh", {
            provider: "kokoro-zh-native",
            model: fallbackVoice,
            speed: p.speed,
          })
          .then((res) => (res && typeof res.wav_path === "string" && res.wav_path ? res.wav_path : null))
          .catch(() => null);
        if (genId !== generationIdRef.current) return;
      }

      // When current segment is GPU, kick off serial GPU prefetch right AFTER current synthesis completes
      if (curIsIndex) {
        pumpGpuPrefetchQueue(index, genId, segList);
      }

      if (!wavPath) {
        if (onRemoteTtsUnavailableRef.current) {
          stop();
          onRemoteTtsUnavailableRef.current();
          return;
        }
        consecutiveFailuresRef.current += 1;
        const hasMore = index + 1 < segList.length;
        if (hasMore && consecutiveFailuresRef.current < 3) {
          onNoticeRef.current(`第 ${index + 1} 段朗读合成失败，已跳过继续`);
          void playSegmentAt(index + 1, genId, segList);
          return;
        }
        onNoticeRef.current("当前朗读引擎暂不可用，请检查语音包或声线设置");
        stop();
        return;
      }

      // Eagerly attach standby <audio> preloader for seg[index + 1] as soon as its wav resolves
      if (nextSeg) {
        const nextReq = buildTtsRequestForSegment(nextSeg);
        if (!nextReq.muted) {
          const nextCachedPromise = prefetchCacheRef.current.get(buildPrefetchKey(nextReq));
          const standbyPromise =
            nextCachedPromise ??
            (nextReq.provider !== "indextts25-native" ? prefetchSegment(nextSeg) : null);
          if (standbyPromise) {
            void standbyPromise.then((nextWav) => {
              if (!nextWav) return;
              preloadStandbyAudio(nextSeg.id, nextWav, genId, index);
            });
          }
        }
      }

      if (leaseTokenRef.current === null) {
        const lease = await theaterApi.acquireAudioLease().catch(() => null);
        if (genId !== generationIdRef.current) {
          if (typeof lease?.token === "number") {
            void theaterApi.releaseAudioLease(lease.token).catch(() => {});
          }
          return;
        }
        leaseTokenRef.current = typeof lease?.token === "number" ? lease.token : null;
      }

      // Dual-buffered gapless handoff: claim already-decoded standby <audio> when ready
      let audio: HTMLAudioElement;
      let synthSpeed = curReq.speed;
      if (
        preloadedAudioRef.current &&
        preloadedAudioRef.current.segId === curSeg.id &&
        preloadedAudioRef.current.wavPath === wavPath
      ) {
        audio = preloadedAudioRef.current.audio;
        synthSpeed = preloadedAudioSpeedRef.current;
        preloadedAudioRef.current = null;
      } else {
        clearPreloadedAudio();
        audio = new Audio(resolveAudioSrc(wavPath));
        audio.crossOrigin = "anonymous";
      }
      activeAudioBaseSpeedRef.current = synthSpeed > 0 ? synthSpeed : 1.0;
      const desiredRatio = prefsRef.current.speed / activeAudioBaseSpeedRef.current;
      audio.playbackRate = Math.min(2.0, Math.max(0.5, Number.isFinite(desiredRatio) ? desiredRatio : 1.0));
      audioRef.current = audio;

      audio.onended = () => {
        if (genId !== generationIdRef.current) return;
        if (audioRef.current === audio) audioRef.current = null;
        void playSegmentAt(index + 1, genId, segList);
      };

      audio.onerror = () => {
        if (genId !== generationIdRef.current) return;
        if (audioRef.current === audio) audioRef.current = null;
        consecutiveFailuresRef.current += 1;
        if (index + 1 < segList.length && consecutiveFailuresRef.current < 3) {
          onNoticeRef.current(`第 ${index + 1} 段音频播放异常，已跳过继续`);
          void playSegmentAt(index + 1, genId, segList);
          return;
        }
        onNoticeRef.current("音频片段播放失败，已停止朗读");
        stop();
      };

      setStatus("playing");
      theaterAmbientAudio.setDucked(true);
      try {
        await audio.play();
        consecutiveFailuresRef.current = 0;
      } catch {
        if (genId !== generationIdRef.current) return;
        theaterAmbientAudio.setDucked(false);
        onNoticeRef.current("浏览器阻止了自动播放，请点击播放按钮继续");
        setStatus("paused");
      }
    },
    [
      buildPrefetchKey,
      buildTtsRequestForSegment,
      clearPreloadedAudio,
      ensureVoicesLoaded,
      prefetchSegment,
      preloadStandbyAudio,
      pumpGpuPrefetchQueue,
      stop,
      stopAudioElement,
    ],
  );

  const beginQueue = useCallback(
    (segList: TheaterReadingSegment[], startIndex: number, selectionMode: boolean) => {
      onBeforeStartRef.current?.();
      stopPreviewAudio();
      const genId = ++generationIdRef.current;
      segmentsRef.current = segList;
      setSegments(segList);
      setIsSelectionMode(selectionMode);
      void playSegmentAt(startIndex, genId, segList);
    },
    [playSegmentAt, stopPreviewAudio],
  );

  const startFromParagraph = useCallback(
    (paragraphIndex: number) => {
      const segList = extractTheaterReadingSegments({
        paragraphs: pageParagraphsRef.current,
        scope: prefsRef.current.scope,
      });
      if (segList.length === 0) {
        onNoticeRef.current(
          prefsRef.current.scope === "dialogue"
            ? "本页没有可朗读的引号对白，可切换为「全文」朗读"
            : "本页暂无可朗读的正文内容",
        );
        return;
      }
      const targetIdx = Math.max(
        0,
        segList.findIndex((s) => s.paragraphIndex >= paragraphIndex),
      );
      beginQueue(segList, targetIdx, false);
    },
    [beginQueue],
  );

  const startPage = useCallback(() => {
    if (statusRef.current !== "idle") {
      stop();
      return;
    }
    startFromParagraph(0);
  }, [startFromParagraph, stop]);

  const speakSelection = useCallback(
    (text: string) => {
      const segList = extractSelectionReadingSegments(text);
      if (segList.length === 0) {
        onNoticeRef.current("选中文本不含可朗读内容");
        return;
      }
      beginQueue(segList, 0, true);
    },
    [beginQueue],
  );

  const togglePlayPause = useCallback(() => {
    const curStatus = statusRef.current;
    if (curStatus === "idle") {
      startFromParagraph(0);
      return;
    }
    if (curStatus === "loading") return;
    const audio = audioRef.current;
    if (curStatus === "playing") {
      audio?.pause();
      theaterAmbientAudio.setDucked(false);
      setStatus("paused");
      return;
    }
    if (curStatus === "paused") {
      stopPreviewAudio();
      if (audio) {
        theaterAmbientAudio.setDucked(true);
        setStatus("playing");
        void audio.play().catch(() => {
          theaterAmbientAudio.setDucked(false);
          setStatus("paused");
        });
      } else {
        const genId = ++generationIdRef.current;
        void playSegmentAt(currentIndexRef.current, genId, segmentsRef.current);
      }
    }
  }, [playSegmentAt, startFromParagraph, stopPreviewAudio]);

  const nextSegment = useCallback(() => {
    const list = segmentsRef.current;
    if (list.length === 0) return;
    stopPreviewAudio();
    const nextIdx = Math.min(list.length - 1, currentIndexRef.current + 1);
    const genId = ++generationIdRef.current;
    void playSegmentAt(nextIdx, genId, list);
  }, [playSegmentAt, stopPreviewAudio]);

  const prevSegment = useCallback(() => {
    const list = segmentsRef.current;
    if (list.length === 0) return;
    stopPreviewAudio();
    const prevIdx = Math.max(0, currentIndexRef.current - 1);
    const genId = ++generationIdRef.current;
    void playSegmentAt(prevIdx, genId, list);
  }, [playSegmentAt, stopPreviewAudio]);

  const setScope = useCallback(
    (nextScope: TheaterReadingScope) => {
      if (nextScope === prefsRef.current.scope) return;
      updatePrefs({ scope: nextScope });
      if (statusRef.current === "idle" || isSelectionModeRef.current) return;

      const curPara = segmentsRef.current[currentIndexRef.current]?.paragraphIndex ?? 0;
      const rebuilt = extractTheaterReadingSegments({
        paragraphs: pageParagraphsRef.current,
        scope: nextScope,
      });
      if (rebuilt.length === 0) {
        onNoticeRef.current("本页没有可朗读的引号对白，已暂停朗读");
        stop();
        return;
      }
      const nextIdx = Math.max(
        0,
        rebuilt.findIndex((s) => s.paragraphIndex >= curPara),
      );
      beginQueue(rebuilt, nextIdx, false);
    },
    [beginQueue, stop, updatePrefs],
  );

  const setSpeed = useCallback(
    (nextSpeed: number) => {
      const clamped = Math.min(1.6, Math.max(0.6, Number(nextSpeed.toFixed(2))));
      updatePrefs({ speed: clamped });
      clearPreloadedAudio();
      if (audioRef.current) {
        const base = activeAudioBaseSpeedRef.current > 0 ? activeAudioBaseSpeedRef.current : 1.0;
        audioRef.current.playbackRate = Math.min(2.0, Math.max(0.5, clamped / base));
      }
    },
    [clearPreloadedAudio, updatePrefs],
  );

  const cycleSpeed = useCallback(() => {
    const cur = prefsRef.current.speed;
    const idx = THEATER_READER_SPEEDS.findIndex((s) => Math.abs(s - cur) < 0.03);
    const next = THEATER_READER_SPEEDS[(idx + 1) % THEATER_READER_SPEEDS.length];
    setSpeed(next);
  }, [setSpeed]);

  const setNarratorVoice = useCallback(
    (voiceExpr: string) => {
      const clean = voiceExpr.trim();
      if (!clean) return;
      clearPreloadedAudio();
      updatePrefs({ narratorVoice: clean, hasCustomVoices: true });
    },
    [clearPreloadedAudio, updatePrefs],
  );

  const setDialogueVoice = useCallback(
    (voiceExpr: string) => {
      const clean = voiceExpr.trim();
      if (!clean) return;
      clearPreloadedAudio();
      updatePrefs({ dialogueVoice: clean, hasCustomVoices: true });
    },
    [clearPreloadedAudio, updatePrefs],
  );

  const setAutoReadNewTurn = useCallback(
    (enabled: boolean) => {
      updatePrefs({ autoReadNewTurn: enabled });
    },
    [updatePrefs],
  );

  const setEngineMode = useCallback(
    (mode: TheaterReaderEngineMode) => {
      clearPreloadedAudio();
      updatePrefs({ engineMode: mode });
    },
    [clearPreloadedAudio, updatePrefs],
  );

  const setIndexRefAudioPath = useCallback(
    (path: string) => {
      clearPreloadedAudio();
      updatePrefs({ indexRefAudioPath: path.trim() });
    },
    [clearPreloadedAudio, updatePrefs],
  );

  const selectIndexEmoPreset = useCallback(
    (presetId: string, emoAlpha: number, emoVector: number[]) => {
      clearPreloadedAudio();
      updatePrefs({
        indexEmoPresetId: presetId,
        indexEmoAlpha: Math.min(1, Math.max(0, Number(emoAlpha.toFixed(2)))),
        indexEmoVector: sanitizeEmoVector(emoVector),
      });
    },
    [clearPreloadedAudio, updatePrefs],
  );

  const setIndexEmoAlpha = useCallback(
    (alpha: number) => {
      const clamped = Math.min(1, Math.max(0, Number(alpha.toFixed(2))));
      clearPreloadedAudio();
      updatePrefs({ indexEmoAlpha: clamped, indexEmoPresetId: "custom" });
    },
    [clearPreloadedAudio, updatePrefs],
  );

  const setIndexEmoDim = useCallback(
    (dimIndex: number, value: number) => {
      if (dimIndex < 0 || dimIndex >= 8) return;
      const nextVec = [...prefsRef.current.indexEmoVector];
      nextVec[dimIndex] = Math.min(1, Math.max(0, Number(value.toFixed(2))));
      clearPreloadedAudio();
      updatePrefs({ indexEmoVector: nextVec, indexEmoPresetId: "custom" });
    },
    [clearPreloadedAudio, updatePrefs],
  );

  const playPreviewAudio = useCallback(
    (tag: string, promise: Promise<{ wav_path: string } | null>) => {
      stopPreviewAudio();
      if (statusRef.current === "playing") {
        audioRef.current?.pause();
        setStatus("paused");
      } else if (statusRef.current === "loading") {
        generationIdRef.current += 1;
        setStatus("paused");
      } else if (audioRef.current && !audioRef.current.paused) {
        audioRef.current.pause();
      }
      onBeforeStartRef.current?.();

      const token = ++previewTokenRef.current;
      setPreviewingVoice(tag);
      void promise
        .then(async (res) => {
          if (token !== previewTokenRef.current) return;
          const wavPath = res && typeof res.wav_path === "string" ? res.wav_path : null;
          if (!wavPath) {
            if (token === previewTokenRef.current) {
              setPreviewingVoice(null);
              onNoticeRef.current("声线试听暂不可用");
            }
            return;
          }

          let ownedLeaseToken: number | null = null;
          const releaseOwnedLease = () => {
            if (ownedLeaseToken === null) return;
            const toRelease = ownedLeaseToken;
            ownedLeaseToken = null;
            if (previewLeaseTokenRef.current === toRelease) {
              previewLeaseTokenRef.current = null;
              if (leaseTokenRef.current === null) {
                void theaterApi.releaseAudioLease(toRelease).catch(() => {});
              }
            }
          };

          if (leaseTokenRef.current === null && previewLeaseTokenRef.current === null) {
            const lease = await theaterApi.acquireAudioLease().catch(() => null);
            const acquiredToken = typeof lease?.token === "number" ? lease.token : null;
            if (token !== previewTokenRef.current) {
              if (acquiredToken !== null && leaseTokenRef.current === null) {
                void theaterApi.releaseAudioLease(acquiredToken).catch(() => {});
              }
              return;
            }
            if (acquiredToken !== null) {
              if (leaseTokenRef.current === null) {
                ownedLeaseToken = acquiredToken;
                previewLeaseTokenRef.current = acquiredToken;
              } else {
                void theaterApi.releaseAudioLease(acquiredToken).catch(() => {});
              }
            }
          }

          const audio = new Audio(resolveAudioSrc(wavPath));
          audio.crossOrigin = "anonymous";
          if (token !== previewTokenRef.current) {
            releaseOwnedLease();
            return;
          }
          previewAudioRef.current = audio;
          const finishPreview = () => {
            if (previewAudioRef.current === audio) previewAudioRef.current = null;
            releaseOwnedLease();
            if (token === previewTokenRef.current) {
              setPreviewingVoice(null);
            }
          };
          audio.onended = finishPreview;
          audio.onerror = finishPreview;
          try {
            await audio.play();
            if (token !== previewTokenRef.current) {
              audio.onended = null;
              audio.onerror = null;
              audio.pause();
              audio.src = "";
              if (previewAudioRef.current === audio) previewAudioRef.current = null;
              releaseOwnedLease();
            }
          } catch {
            finishPreview();
          }
        })
        .catch(() => {
          if (token === previewTokenRef.current) {
            setPreviewingVoice(null);
          }
        });
    },
    [stopPreviewAudio],
  );

  const previewVoice = useCallback(
    (voiceExpr: string) => {
      const clean = voiceExpr.trim();
      if (!clean) return;
      playPreviewAudio(
        clean,
        commandBus.prepareCachedSpeech(PREVIEW_SAMPLE_TEXT, "gentle", "zh", {
          provider: "kokoro-zh-native",
          model: clean,
          speed: prefsRef.current.speed,
        }),
      );
    },
    [playPreviewAudio],
  );

  const previewIndexTts = useCallback(() => {
    const p = prefsRef.current;
    const prevGpu = activeGpuPromiseRef.current;
    const reqPromise = (async () => {
      if (prevGpu) {
        await prevGpu.catch(() => {});
      }
      return commandBus.prepareCachedSpeech(PREVIEW_SAMPLE_TEXT, "gentle", "zh", {
        provider: "indextts25-native",
        refAudioPath: resolveEffectiveIndexRefAudio(),
        speed: p.speed,
        emoVector: p.indexEmoVector,
        emoAlpha: p.indexEmoAlpha,
      });
    })();
    const tracked = reqPromise.finally(() => {
      if (activeGpuPromiseRef.current === tracked) {
        activeGpuPromiseRef.current = null;
      }
    });
    activeGpuPromiseRef.current = tracked;
    playPreviewAudio("__indextts25__", tracked);
  }, [playPreviewAudio, resolveEffectiveIndexRefAudio]);

  // Stop playback cleanly when switching session, card, or turning page
  useEffect(() => {
    if (prevPageIdentityRef.current !== pageIdentityKey) {
      prevPageIdentityRef.current = pageIdentityKey;
      if (statusRef.current !== "idle") {
        stop();
      }
    }
  }, [pageIdentityKey, stop]);

  // Stop active narration immediately on turn start/continue, and auto-read newly finished turns when enabled
  useEffect(() => {
    const wasSending = prevSendingRef.current;
    prevSendingRef.current = sending;
    if (!wasSending && sending) {
      if (statusRef.current !== "idle") {
        stop();
      }
      return;
    }
    if (
      wasSending &&
      !sending &&
      !isLiveStreamingTurn &&
      prefsRef.current.autoReadNewTurn &&
      pageParagraphsRef.current.length > 0
    ) {
      const timer = window.setTimeout(() => {
        if (statusRef.current === "idle" && pageParagraphsRef.current.length > 0) {
          startFromParagraph(0);
        }
      }, 160);
      return () => window.clearTimeout(timer);
    }
  }, [sending, isLiveStreamingTurn, startFromParagraph, stop]);

  // Clear standby preloaded audio when multi-speaker voice casting config changes
  useEffect(() => {
    clearPreloadedAudio();
  }, [clearPreloadedAudio, multiSpeakerEnabled, speakerVoiceMap, userName, charName, guestCardVoices]);

  // Automatically duck ambient soundscape whenever reader or voice preview plays
  useEffect(() => {
    theaterAmbientAudio.setDucked(status === "playing" || previewingVoice !== null);
  }, [status, previewingVoice]);

  // Smoothly scroll the active paragraph into view when playback advances
  const activeSegment = segments[currentIndex] ?? null;
  const activeSpeaker =
    status !== "idle" && activeSegment ? buildTtsRequestForSegment(activeSegment).speaker : null;
  const activeParagraphIndex =
    status !== "idle" && activeSegment && activeSegment.paragraphIndex >= 0
      ? activeSegment.paragraphIndex
      : null;

  useEffect(() => {
    if (status !== "playing" || activeParagraphIndex === null) return;
    const container = manuscriptScrollRef.current;
    if (!container) return;
    const el = container.querySelector<HTMLElement>(
      `[data-reader-para="${activeParagraphIndex}"]`,
    );
    if (el && typeof el.scrollIntoView === "function") {
      el.scrollIntoView({ block: "nearest", behavior: "smooth" });
    }
  }, [status, activeParagraphIndex, manuscriptScrollRef]);

  // Cleanup on unmount
  useEffect(() => {
    return () => {
      generationIdRef.current += 1;
      gpuPrefetchPendingRef.current = null;
      stopAudioElement();
      clearPreloadedAudio();
      stopPreviewAudio();
      releaseLease();
      theaterAmbientAudio.setDucked(false);
    };
  }, [clearPreloadedAudio, releaseLease, stopAudioElement, stopPreviewAudio]);

  const indexReady = Boolean(voicesInfo?.indexTts25?.ready);
  const effectiveEngineMode: TheaterReaderEngineMode =
    prefs.engineMode === "kokoro" || !indexReady ? "kokoro" : prefs.engineMode;
  const cardBoundRefAudioPath = activeCard?.voiceBinding?.refAudioPath?.trim() || null;
  const effectiveIndexRefAudioPath =
    cardBoundRefAudioPath ||
    prefs.indexRefAudioPath.trim() ||
    voicesInfo?.indexTts25?.defaultRefAudioPath?.trim() ||
    voicesInfo?.indexTts25?.sampleRefAudios?.[0]?.path?.trim() ||
    "";

  return {
    status,
    segments,
    currentIndex,
    activeSegment,
    activeSpeaker,
    activeParagraphIndex,
    multiSpeakerEnabled: Boolean(multiSpeakerEnabled),
    isSelectionMode,
    scope: prefs.scope,
    speed: prefs.speed,
    narratorVoice: prefs.narratorVoice,
    dialogueVoice: prefs.dialogueVoice,
    autoReadNewTurn: prefs.autoReadNewTurn,
    engineMode: prefs.engineMode,
    effectiveEngineMode,
    indexReady,
    indexRefAudioPath: prefs.indexRefAudioPath,
    effectiveIndexRefAudioPath,
    cardBoundRefAudioPath,
    indexEmoPresetId: prefs.indexEmoPresetId,
    indexEmoAlpha: prefs.indexEmoAlpha,
    indexEmoVector: prefs.indexEmoVector,
    voicesInfo,
    loadingVoices,
    previewingVoice,
    ensureVoicesLoaded,
    resetVoicesCache,
    startPage,
    startFromParagraph,
    speakSelection,
    togglePlayPause,
    nextSegment,
    prevSegment,
    stop,
    setScope,
    cycleSpeed,
    setSpeed,
    setNarratorVoice,
    setDialogueVoice,
    setAutoReadNewTurn,
    setEngineMode,
    setIndexRefAudioPath,
    selectIndexEmoPreset,
    setIndexEmoAlpha,
    setIndexEmoDim,
    previewVoice,
    previewIndexTts,
  };
}
