/**
 * Procedural WebAudio Ambient Soundscape Crossfader + Optional File Loop + Ducking
 * for 《妮可冒险谭》 Theater.
 *
 * Safety & Architecture Rules:
 * - NEVER acquires or touches `AudioSurfaceLease` (exclusive foreground TTS lease).
 * - Dedicated lazy `AudioContext`, created only after user gesture when enabled.
 * - Zero asset footprint: smooth, warm filtered pink/brown noise + slow LFOs + subtle
 *   organic accents (rain droplets, hearth crackle, tavern murmur, forest wind, study tone).
 * - Optional external/local `.ogg`/`.mp3`/`.wav` loop URL via `setCustomTrackUrl(url)`
 *   with automatic fallback to the active procedural mood bed if loading or decoding fails.
 * - Automatic 12 dB (`0.25x`) speech ducking via `setDucked(true/false)` (0.25s attack, 0.6s release).
 * - Auto-pauses cleanly on `document.hidden` and resumes on visible if enabled.
 */

import { convertFileSrc } from "@tauri-apps/api/core";

export type TheaterAmbientPresetId =
  | "rain"
  | "hearth"
  | "tavern"
  | "wind_forest"
  | "study"
  | "silent";

export type TheaterAmbientMode = "auto" | TheaterAmbientPresetId;

export type TheaterAmbientCustomTrackStatus = "none" | "loading" | "playing" | "error";

export interface TheaterAmbientPresetMeta {
  id: TheaterAmbientPresetId;
  label: string;
  hint: string;
}

export const THEATER_AMBIENT_PRESETS: readonly TheaterAmbientPresetMeta[] = [
  { id: "rain", label: "夜雨听檐", hint: "温润雨幕与轻柔雨滴声，适合雨夜与室内静谈" },
  { id: "hearth", label: "壁炉暖火", hint: "低沉炉火底噪与偶发柴薪噼啪声，适合旅舍与冬夜" },
  { id: "tavern", label: "酒馆微喧", hint: "远处柔和室内人声嗡鸣与木杯轻响，适合城镇与客栈" },
  { id: "wind_forest", label: "林间夜风", hint: "松风起伏与远空微寒气流，适合荒野、山林与雪境" },
  { id: "study", label: "静谧书房", hint: "极轻暖室底音与微弱烛火空气感，适合深夜与书卷场景" },
  { id: "silent", label: "静默无声", hint: "暂停环境音铺底" },
] as const;

export interface TheaterAmbientPrefs {
  enabled: boolean;
  volume: number;
  mutedForCardBgm: boolean;
  mode: TheaterAmbientMode;
}

export interface TheaterAmbientSnapshot {
  enabled: boolean;
  volume: number;
  mutedForCardBgm: boolean;
  mode: TheaterAmbientMode;
  sceneMoodRaw: string;
  resolvedPreset: TheaterAmbientPresetId;
  ducked: boolean;
  hiddenPaused: boolean;
  awaitingGesture: boolean;
  isPlaying: boolean;
  customTrackUrl: string | null;
  customTrackStatus: TheaterAmbientCustomTrackStatus;
  customTrackError: string | null;
}

export interface SlashBgmDirectiveLike {
  command?: string;
  action: string;
  url?: string | null;
  mood?: string | null;
  volume?: string | number | null;
  loopEnabled?: boolean | null;
  loop?: boolean | null;
}

const AMBIENT_PREFS_STORAGE_KEY = "elaina_theater_ambient_prefs_v1";
const CROSSFADE_SECONDS = 1.2;
const DUCK_TARGET_GAIN = 0.25; // ~ -12 dB
const DUCK_ATTACK_TAU = 0.08; // ~95.6% settled in 0.25s
const DUCK_RELEASE_TAU = 0.19; // ~95.8% settled in 0.60s
const MAX_MASTER_GAIN = 0.62; // keeps ambient comfortably under foreground speech/foley

const DEFAULT_PREFS: TheaterAmbientPrefs = {
  enabled: false,
  volume: 0.38,
  mutedForCardBgm: false,
  mode: "auto",
};

const VALID_PRESETS = new Set<TheaterAmbientPresetId>([
  "rain",
  "hearth",
  "tavern",
  "wind_forest",
  "study",
  "silent",
]);

function clamp01(v: number, fallback = DEFAULT_PREFS.volume): number {
  if (!Number.isFinite(v)) return fallback;
  return Math.max(0, Math.min(1, v));
}

function isValidPreset(v: unknown): v is TheaterAmbientPresetId {
  return typeof v === "string" && VALID_PRESETS.has(v as TheaterAmbientPresetId);
}

function isValidMode(v: unknown): v is TheaterAmbientMode {
  return v === "auto" || isValidPreset(v);
}

/**
 * Maps arbitrary Chinese or English `bgm_mood` / `scene_tag` / `lighting` descriptors
 * onto one of the built-in procedural ambient presets.
 */
export function resolveAmbientMoodFromText(
  bgmMood?: string | null,
  sceneTag?: string | null,
  lighting?: string | null,
): TheaterAmbientPresetId {
  const raw = `${bgmMood ?? ""} ${sceneTag ?? ""} ${lighting ?? ""}`.trim().toLowerCase();
  if (!raw) return "study";

  // Direct preset keyword match first
  if (isValidPreset(bgmMood?.trim().toLowerCase())) {
    return bgmMood!.trim().toLowerCase() as TheaterAmbientPresetId;
  }

  if (/(?:静音|无声|关闭|silent|mute|none|off)\b/i.test(raw)) {
    return "silent";
  }

  if (
    /(?:夜雨|细雨|暴雨|雷雨|阵雨|大雨|小雨|雨夜|雨声|下雨|梅雨|阴雨|rain|drizzle|storm|downpour|thunder|monsoon)/i.test(
      raw,
    )
  ) {
    return "rain";
  }

  if (
    /(?:壁炉|炉火|篝火|炭火|柴火|温暖|暖炉|烛火|火堆|烤火|温馨|hearth|fireplace|campfire|ember|warmth|cozy|firelight)/i.test(
      raw,
    )
  ) {
    return "hearth";
  }

  if (
    /(?:酒馆|客栈|酒楼|茶楼|热闹|街市|集市|市集|集镇|喧闹|街道|集场|酒肆|宴会|欢腾|tavern|inn|pub|market|bazaar|crowd|bustling|lively|town_square|festival)/i.test(
      raw,
    )
  ) {
    return "tavern";
  }

  if (
    /(?:森林|山林|密林|夜风|寒风|大风|微风|雪夜|暴雪|风雪|降雪|寒冷|冰原|荒野|山谷|松林|雪|寒|风|forest|woods|wind|breeze|gale|snow|blizzard|winter|frost|cold|wilderness|mountain)/i.test(
      raw,
    )
  ) {
    return "wind_forest";
  }

  if (
    /(?:书房|静谧|深夜|午夜|图书馆|安静|月夜|夜色|学院|古堡|寝室|卧室|室内|静夜|幽静|寂静|study|library|quiet|calm|midnight|night|chamber|bedroom|moonlight|peaceful|gentle|serene)/i.test(
      raw,
    )
  ) {
    return "study";
  }

  // Fallback for unrecognized descriptive moods: gentle study tone
  return "study";
}

function resolveTrackUrl(rawUrl: string): string {
  const trimmed = rawUrl.trim();
  if (/^(?:https?:|blob:|data:|asset:|tauri:)/i.test(trimmed)) {
    return trimmed;
  }
  try {
    return convertFileSrc(trimmed);
  } catch {
    return trimmed;
  }
}

function loadAmbientPrefs(): TheaterAmbientPrefs {
  try {
    if (typeof localStorage === "undefined") return { ...DEFAULT_PREFS };
    const raw = localStorage.getItem(AMBIENT_PREFS_STORAGE_KEY);
    if (!raw) return { ...DEFAULT_PREFS };
    const parsed = JSON.parse(raw) as Partial<TheaterAmbientPrefs>;
    return {
      enabled: Boolean(parsed.enabled),
      volume:
        typeof parsed.volume === "number"
          ? clamp01(parsed.volume, DEFAULT_PREFS.volume)
          : DEFAULT_PREFS.volume,
      mutedForCardBgm: Boolean(parsed.mutedForCardBgm),
      mode: isValidMode(parsed.mode) ? parsed.mode : DEFAULT_PREFS.mode,
    };
  } catch {
    return { ...DEFAULT_PREFS };
  }
}

function saveAmbientPrefs(prefs: TheaterAmbientPrefs) {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(AMBIENT_PREFS_STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // Ignore storage quota or private-mode errors
  }
}

interface ActiveBedHandle {
  key: string;
  gain: GainNode;
  sources: AudioScheduledSourceNode[];
  nodes: AudioNode[];
  timers: number[];
  disposed: boolean;
}

class TheaterAmbientAudioEngine {
  private ctx: AudioContext | null = null;
  private bedInput: GainNode | null = null;
  private duckGain: GainNode | null = null;
  private masterGain: GainNode | null = null;

  private pinkBuffer: AudioBuffer | null = null;
  private brownBuffer: AudioBuffer | null = null;

  private activeBed: ActiveBedHandle | null = null;
  private fadingBeds = new Set<ActiveBedHandle>();

  private prefs: TheaterAmbientPrefs = loadAmbientPrefs();
  private sceneMoodRaw = "";
  private resolvedPreset: TheaterAmbientPresetId = "study";
  private ducked = false;
  private hiddenPaused = false;
  private awaitingGesture = false;

  private customTrackUrl: string | null = null;
  private customTrackBuffer: AudioBuffer | null = null;
  private customTrackStatus: TheaterAmbientCustomTrackStatus = "none";
  private customTrackError: string | null = null;
  private trackLoadSeq = 0;
  private activeSfxPlayers = new Set<HTMLAudioElement>();

  private gestureListenersInstalled = false;
  private visibilityListenerInstalled = false;
  private listeners = new Set<(snapshot: TheaterAmbientSnapshot) => void>();
  private cachedSnapshot: TheaterAmbientSnapshot | null = null;

  constructor() {
    this.resolvedPreset = this.computeResolvedPreset();
    if (typeof document !== "undefined") {
      this.hiddenPaused = Boolean(document.hidden);
      this.installVisibilityListener();
    }
    if (this.prefs.enabled) {
      this.awaitingGesture = true;
      this.installGestureUnlockListeners();
    }
  }

  private computeResolvedPreset(): TheaterAmbientPresetId {
    if (this.prefs.mode !== "auto") {
      return this.prefs.mode;
    }
    return resolveAmbientMoodFromText(this.sceneMoodRaw);
  }

  private isAudiblyActive(): boolean {
    return (
      this.prefs.enabled &&
      !this.prefs.mutedForCardBgm &&
      !this.hiddenPaused &&
      this.prefs.volume > 0.002 &&
      (this.customTrackBuffer !== null || this.resolvedPreset !== "silent")
    );
  }

  private emitChange() {
    this.cachedSnapshot = null;
    if (this.listeners.size === 0) return;
    const snap = this.getSnapshot();
    for (const listener of this.listeners) {
      try {
        listener(snap);
      } catch {
        // Isolate subscriber exceptions
      }
    }
  }

  getSnapshot(): TheaterAmbientSnapshot {
    if (this.cachedSnapshot) return this.cachedSnapshot;
    const playing =
      this.isAudiblyActive() &&
      this.ctx !== null &&
      this.ctx.state === "running" &&
      this.activeBed !== null;
    const snap: TheaterAmbientSnapshot = {
      enabled: this.prefs.enabled,
      volume: this.prefs.volume,
      mutedForCardBgm: this.prefs.mutedForCardBgm,
      mode: this.prefs.mode,
      sceneMoodRaw: this.sceneMoodRaw,
      resolvedPreset: this.resolvedPreset,
      ducked: this.ducked,
      hiddenPaused: this.hiddenPaused,
      awaitingGesture: this.awaitingGesture,
      isPlaying: playing,
      customTrackUrl: this.customTrackUrl,
      customTrackStatus: this.customTrackStatus,
      customTrackError: this.customTrackError,
    };
    this.cachedSnapshot = snap;
    return snap;
  }

  subscribe(listener: (snapshot: TheaterAmbientSnapshot) => void): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  // ── Public Controls ───────────────────────────────────────────────────────

  setEnabled(enabled: boolean) {
    const next = Boolean(enabled);
    if (this.prefs.enabled === next) {
      if (next && this.awaitingGesture) {
        this.unlockFromUserGesture();
      }
      return;
    }
    this.prefs = { ...this.prefs, enabled: next };
    saveAmbientPrefs(this.prefs);

    if (next) {
      this.tryActivatePlayback();
    } else {
      this.awaitingGesture = false;
      this.removeGestureUnlockListeners();
      this.fadeOutAndStopAllBeds(0.45);
      this.syncMasterGain(0.08);
    }
    this.emitChange();
  }

  setVolume(volume: number) {
    const clamped = clamp01(volume, this.prefs.volume);
    if (Math.abs(this.prefs.volume - clamped) < 0.001) return;
    this.prefs = { ...this.prefs, volume: clamped };
    saveAmbientPrefs(this.prefs);

    if (this.isAudiblyActive()) {
      this.tryActivatePlayback();
    }
    this.syncMasterGain(0.06);
    this.emitChange();
  }

  setMutedForCardBgm(muted: boolean) {
    const next = Boolean(muted);
    if (this.prefs.mutedForCardBgm === next) return;
    this.prefs = { ...this.prefs, mutedForCardBgm: next };
    saveAmbientPrefs(this.prefs);

    if (next) {
      this.syncMasterGain(0.12);
    } else if (this.isAudiblyActive()) {
      this.tryActivatePlayback();
      this.syncMasterGain(0.25);
    }
    this.emitChange();
  }

  /**
   * Smoothly attenuates ambient bed by ~12 dB (0.25x) over ~0.25s while foreground
   * TTS / Theater Reader plays, and restores to 1.0x over ~0.6s after speech ends.
   * Never acquires `AudioSurfaceLease`.
   */
  setDucked(ducked: boolean) {
    const next = Boolean(ducked);
    if (this.ducked === next) return;
    this.ducked = next;
    this.syncDuckGain();
    this.emitChange();
  }

  setMode(mode: TheaterAmbientMode) {
    if (!isValidMode(mode)) return;
    if (this.prefs.mode === mode) return;
    this.prefs = { ...this.prefs, mode };
    saveAmbientPrefs(this.prefs);
    const nextPreset = this.computeResolvedPreset();
    const changed = nextPreset !== this.resolvedPreset;
    this.resolvedPreset = nextPreset;
    if (changed || this.isAudiblyActive()) {
      this.syncActiveBed();
    }
    this.emitChange();
  }

  setSceneMood(
    bgmMood?: string | null,
    sceneTag?: string | null,
    lighting?: string | null,
  ): TheaterAmbientPresetId {
    const combined = [bgmMood, sceneTag, lighting]
      .map((s) => (s ?? "").trim())
      .filter(Boolean)
      .join(" ");
    this.sceneMoodRaw = combined;
    const nextPreset = this.computeResolvedPreset();
    if (nextPreset !== this.resolvedPreset) {
      this.resolvedPreset = nextPreset;
      this.syncActiveBed();
      this.emitChange();
    }
    return this.resolvedPreset;
  }

  /**
   * Convenience helper accepting either an explicit preset ID (`"rain"`, `"hearth"`,
   * `"tavern"`, `"wind_forest"`, `"study"`, `"silent"`, `"auto"`) or an arbitrary
   * Chinese/English `bgm_mood` descriptor string.
   */
  setMood(mood: TheaterAmbientMode | string | null | undefined): TheaterAmbientPresetId {
    const trimmed = (mood ?? "").trim();
    if (!trimmed) {
      return this.setSceneMood("");
    }
    const lower = trimmed.toLowerCase();
    if (isValidMode(lower)) {
      this.setMode(lower);
      return this.resolvedPreset;
    }
    return this.setSceneMood(trimmed);
  }

  /**
   * Optionally loads an external or local `.ogg`/`.mp3`/`.wav` loop track.
   * Gracefully falls back to the active procedural mood bed if fetch or decode fails.
   */
  async setCustomTrackUrl(url: string | null): Promise<boolean> {
    const cleaned = url?.trim() || null;
    if (cleaned === this.customTrackUrl) {
      return this.customTrackStatus === "playing";
    }

    const seq = ++this.trackLoadSeq;
    this.customTrackUrl = cleaned;
    this.customTrackBuffer = null;
    this.customTrackError = null;

    if (!cleaned) {
      this.customTrackStatus = "none";
      this.syncActiveBed();
      this.emitChange();
      return false;
    }

    this.customTrackStatus = "loading";
    this.emitChange();

    const ctx = this.ensureContext(true);
    if (!ctx) {
      if (seq === this.trackLoadSeq) {
        this.customTrackStatus = "error";
        this.customTrackError = "WebAudio 不可用，已回退至内置环境声景";
        this.syncActiveBed();
        this.emitChange();
      }
      return false;
    }

    try {
      const resolved = resolveTrackUrl(cleaned);
      const resp = await fetch(resolved);
      if (!resp.ok) {
        throw new Error(`HTTP ${resp.status}`);
      }
      const arr = await resp.arrayBuffer();
      if (seq !== this.trackLoadSeq) return false;
      const decoded = await ctx.decodeAudioData(arr.slice(0));
      if (seq !== this.trackLoadSeq) return false;

      this.customTrackBuffer = decoded;
      this.customTrackStatus = "playing";
      this.customTrackError = null;
      this.syncActiveBed();
      this.emitChange();
      return true;
    } catch (err) {
      if (seq !== this.trackLoadSeq) return false;
      this.customTrackBuffer = null;
      this.customTrackStatus = "error";
      this.customTrackError =
        err instanceof Error ? `自定义音轨加载失败（${err.message}），已回退内置声景` : "自定义音轨加载失败，已回退内置声景";
      this.syncActiveBed();
      this.emitChange();
      return false;
    }
  }

  /**
   * Plays an overlapping one-shot SFX audio clip without interrupting the ambient bed
   * or touching `AudioSurfaceLease`.
   */
  async playSfx(url: string, volume?: number): Promise<boolean> {
    const cleaned = (url ?? "").trim();
    if (!cleaned || typeof Audio === "undefined") return false;
    try {
      const resolved = resolveTrackUrl(cleaned);
      const el = new Audio(resolved);
      const effVol =
        typeof volume === "number" && Number.isFinite(volume)
          ? clamp01(volume, this.prefs.volume)
          : clamp01(this.prefs.volume, 0.6);
      el.volume = effVol;
      el.loop = false;
      this.activeSfxPlayers.add(el);
      const cleanup = () => {
        this.activeSfxPlayers.delete(el);
        try {
          el.src = "";
        } catch {
          // ignore
        }
      };
      el.addEventListener("ended", cleanup, { once: true });
      el.addEventListener("error", cleanup, { once: true });
      await el.play();
      return true;
    } catch {
      return false;
    }
  }

  /**
   * Applies a structured `/bgm` or `/music` slash directive emitted by `SlashEngine`.
   */
  async applySlashBgmDirective(directive: SlashBgmDirectiveLike | null | undefined): Promise<boolean> {
    if (!directive || typeof directive !== "object") return false;
    const action = String(directive.action ?? "").trim().toLowerCase();
    const rawVol = directive.volume;
    let parsedVol: number | undefined;
    if (typeof rawVol === "number" && Number.isFinite(rawVol)) {
      parsedVol = rawVol > 1 ? clamp01(rawVol / 100) : clamp01(rawVol);
    } else if (typeof rawVol === "string" && rawVol.trim()) {
      const trimmedVol = rawVol.trim();
      const isPercent = trimmedVol.endsWith("%");
      const num = Number.parseFloat(isPercent ? trimmedVol.slice(0, -1) : trimmedVol);
      if (Number.isFinite(num)) {
        parsedVol = isPercent || num > 1 ? clamp01(num / 100) : clamp01(num);
      }
    }
    if (parsedVol !== undefined) {
      this.setVolume(parsedVol);
    }

    const url = typeof directive.url === "string" ? directive.url.trim() : "";
    const mood = typeof directive.mood === "string" ? directive.mood.trim() : "";

    if (action === "sfx") {
      return url ? this.playSfx(url, parsedVol) : false;
    }
    if (action === "stop" || action === "off" || action === "clear" || action === "none" || action === "mute") {
      await this.setCustomTrackUrl(null);
      this.setEnabled(false);
      return true;
    }
    if (action === "pause") {
      this.setEnabled(false);
      return true;
    }
    if (action === "resume" || action === "unpause") {
      this.setMutedForCardBgm(false);
      this.setEnabled(true);
      return true;
    }
    if (action === "play" || url || mood) {
      this.setMutedForCardBgm(false);
      this.setEnabled(true);
      if (url) {
        if (mood) {
          this.setMood(mood);
        }
        return this.setCustomTrackUrl(url);
      }
      if (mood) {
        await this.setCustomTrackUrl(null);
        this.setMood(mood);
        return true;
      }
      return true;
    }
    return false;
  }

  /** Called automatically on first user gesture (or explicitly from click handlers). */
  unlockFromUserGesture() {
    if (!this.prefs.enabled) return;
    this.tryActivatePlayback();
  }

  dispose() {
    this.trackLoadSeq += 1;
    for (const sfx of Array.from(this.activeSfxPlayers)) {
      try {
        sfx.pause();
        sfx.src = "";
      } catch {
        // ignore
      }
    }
    this.activeSfxPlayers.clear();
    this.removeGestureUnlockListeners();
    this.removeVisibilityListener();
    this.disposeAllBedsImmediately();
    if (this.ctx && this.ctx.state !== "closed") {
      void this.ctx.close().catch(() => {});
    }
    this.ctx = null;
    this.bedInput = null;
    this.duckGain = null;
    this.masterGain = null;
    this.pinkBuffer = null;
    this.brownBuffer = null;
    this.customTrackUrl = null;
    this.customTrackBuffer = null;
    this.customTrackStatus = "none";
    this.customTrackError = null;
    this.ducked = false;
    this.hiddenPaused = false;
    this.awaitingGesture = false;
    this.cachedSnapshot = null;
    this.listeners.clear();
  }

  // ── Lifecycle & Autoplay Hygiene ──────────────────────────────────────────

  private readonly handleUserGesture = () => {
    this.unlockFromUserGesture();
  };

  private readonly handleVisibilityChange = () => {
    if (typeof document === "undefined") return;
    const hidden = Boolean(document.hidden);
    if (hidden === this.hiddenPaused) return;
    this.hiddenPaused = hidden;

    if (hidden) {
      this.syncMasterGain(0.08);
      if (this.ctx && this.ctx.state === "running") {
        // Suspend context shortly after fade-out to save CPU/battery in background
        const ctxRef = this.ctx;
        window.setTimeout(() => {
          if (this.hiddenPaused && this.ctx === ctxRef && ctxRef.state === "running") {
            void ctxRef.suspend().catch(() => {});
          }
        }, 260);
      }
    } else if (this.isAudiblyActive()) {
      this.tryActivatePlayback();
      this.syncMasterGain(0.28);
    }
    this.emitChange();
  };

  private installVisibilityListener() {
    if (this.visibilityListenerInstalled || typeof document === "undefined") return;
    this.visibilityListenerInstalled = true;
    this.hiddenPaused = Boolean(document.hidden);
    document.addEventListener("visibilitychange", this.handleVisibilityChange);
  }

  private removeVisibilityListener() {
    if (!this.visibilityListenerInstalled || typeof document === "undefined") return;
    this.visibilityListenerInstalled = false;
    document.removeEventListener("visibilitychange", this.handleVisibilityChange);
  }

  private installGestureUnlockListeners() {
    if (this.gestureListenersInstalled || typeof window === "undefined") return;
    this.gestureListenersInstalled = true;
    window.addEventListener("pointerdown", this.handleUserGesture, {
      passive: true,
      capture: true,
    });
    window.addEventListener("keydown", this.handleUserGesture, {
      passive: true,
      capture: true,
    });
    window.addEventListener("click", this.handleUserGesture, {
      passive: true,
      capture: true,
    });
  }

  private removeGestureUnlockListeners() {
    if (!this.gestureListenersInstalled || typeof window === "undefined") return;
    this.gestureListenersInstalled = false;
    window.removeEventListener("pointerdown", this.handleUserGesture, { capture: true });
    window.removeEventListener("keydown", this.handleUserGesture, { capture: true });
    window.removeEventListener("click", this.handleUserGesture, { capture: true });
  }

  private ensureContext(allowWithoutAudible = false): AudioContext | null {
    if (!allowWithoutAudible && !this.prefs.enabled) return null;
    if (typeof window === "undefined") return null;

    this.installVisibilityListener();

    const AudioCtx =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return null;

    if (!this.ctx || this.ctx.state === "closed") {
      try {
        const ctx = new AudioCtx();

        const bedInput = ctx.createGain();
        bedInput.gain.value = 1.0;

        // Warm acoustic shaping bus: gentle low-shelf body + smooth 3.8 kHz anti-harshness rolloff
        const warmShelf = ctx.createBiquadFilter();
        warmShelf.type = "lowshelf";
        warmShelf.frequency.value = 180;
        warmShelf.gain.value = 2.0;

        const softRolloff = ctx.createBiquadFilter();
        softRolloff.type = "lowpass";
        softRolloff.frequency.value = 3800;
        softRolloff.Q.value = 0.6;

        const compressor = ctx.createDynamicsCompressor();
        compressor.threshold.value = -18;
        compressor.knee.value = 16;
        compressor.ratio.value = 2.5;
        compressor.attack.value = 0.015;
        compressor.release.value = 0.18;

        const duckGain = ctx.createGain();
        duckGain.gain.value = this.ducked ? DUCK_TARGET_GAIN : 1.0;

        const masterGain = ctx.createGain();
        masterGain.gain.value = this.isAudiblyActive() ? this.prefs.volume * MAX_MASTER_GAIN : 0;

        bedInput.connect(warmShelf);
        warmShelf.connect(softRolloff);
        softRolloff.connect(compressor);
        compressor.connect(duckGain);
        duckGain.connect(masterGain);
        masterGain.connect(ctx.destination);

        this.ctx = ctx;
        this.bedInput = bedInput;
        this.duckGain = duckGain;
        this.masterGain = masterGain;
        this.pinkBuffer = null;
        this.brownBuffer = null;

        ctx.addEventListener("statechange", () => {
          if (this.ctx !== ctx) return;
          if (ctx.state === "running") {
            this.awaitingGesture = false;
            this.removeGestureUnlockListeners();
            this.syncActiveBed();
          }
          this.emitChange();
        });
      } catch {
        return null;
      }
    }

    return this.ctx;
  }

  private tryActivatePlayback() {
    if (!this.prefs.enabled) return;
    this.installVisibilityListener();
    if (this.hiddenPaused) return;

    const ctx = this.ensureContext(false);
    if (!ctx) return;

    if (ctx.state === "suspended") {
      this.awaitingGesture = true;
      this.installGestureUnlockListeners();
      void ctx
        .resume()
        .then(() => {
          if (this.ctx === ctx && ctx.state === "running") {
            this.awaitingGesture = false;
            this.removeGestureUnlockListeners();
            this.syncMasterGain(0.18);
            this.syncDuckGain();
            this.syncActiveBed();
            this.emitChange();
          }
        })
        .catch(() => {
          this.awaitingGesture = true;
          this.installGestureUnlockListeners();
        });
    } else if (ctx.state === "running") {
      this.awaitingGesture = false;
      this.removeGestureUnlockListeners();
      this.syncMasterGain(0.18);
      this.syncDuckGain();
      this.syncActiveBed();
    }
  }

  private syncMasterGain(timeConstant = 0.08) {
    if (!this.ctx || !this.masterGain) return;
    const target = this.isAudiblyActive() ? this.prefs.volume * MAX_MASTER_GAIN : 0;
    const now = this.ctx.currentTime;
    try {
      this.masterGain.gain.setTargetAtTime(target, now, Math.max(0.015, timeConstant));
    } catch {
      this.masterGain.gain.value = target;
    }
  }

  private syncDuckGain() {
    if (!this.ctx || !this.duckGain) return;
    const target = this.ducked ? DUCK_TARGET_GAIN : 1.0;
    const tau = this.ducked ? DUCK_ATTACK_TAU : DUCK_RELEASE_TAU;
    const now = this.ctx.currentTime;
    try {
      this.duckGain.gain.setTargetAtTime(target, now, tau);
    } catch {
      this.duckGain.gain.value = target;
    }
  }

  // ── Seamless Looping Noise Buffers ────────────────────────────────────────

  /**
   * Generates a 4-second seamless crossfaded Paul Kellet Pink Noise buffer (-3 dB/oct)
   * with zero loop-boundary click.
   */
  private ensurePinkBuffer(ctx: AudioContext): AudioBuffer {
    if (this.pinkBuffer && this.pinkBuffer.sampleRate === ctx.sampleRate) {
      return this.pinkBuffer;
    }
    const seconds = 4.0;
    const fadeLen = Math.floor(ctx.sampleRate * 0.25);
    const len = Math.floor(ctx.sampleRate * seconds);
    const raw = new Float32Array(len + fadeLen);

    let b0 = 0;
    let b1 = 0;
    let b2 = 0;
    let b3 = 0;
    let b4 = 0;
    let b5 = 0;
    let b6 = 0;
    let peak = 0.001;

    for (let i = 0; i < raw.length; i++) {
      const white = Math.random() * 2 - 1;
      b0 = 0.99886 * b0 + white * 0.0555179;
      b1 = 0.99332 * b1 + white * 0.0750759;
      b2 = 0.96900 * b2 + white * 0.1538520;
      b3 = 0.86650 * b3 + white * 0.3104856;
      b4 = 0.55000 * b4 + white * 0.5329522;
      b5 = -0.7616 * b5 - white * 0.0168980;
      const sample = b0 + b1 + b2 + b3 + b4 + b5 + b6 + white * 0.5362;
      b6 = white * 0.115926;
      raw[i] = sample;
      const abs = Math.abs(sample);
      if (abs > peak) peak = abs;
    }

    const buffer = ctx.createBuffer(1, len, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    const norm = 0.78 / peak;
    for (let i = 0; i < len; i++) {
      if (i < fadeLen) {
        const t = i / fadeLen;
        const fadeIn = Math.sin(t * Math.PI * 0.5);
        const fadeOut = Math.cos(t * Math.PI * 0.5);
        data[i] = (raw[i] * fadeIn + raw[len + i] * fadeOut) * norm;
      } else {
        data[i] = raw[i] * norm;
      }
    }
    this.pinkBuffer = buffer;
    return buffer;
  }

  /**
   * Generates a 4-second seamless crossfaded Brown Noise buffer (-6 dB/oct)
   * for warm low-frequency air, distant thunder/rain floor, and fireplace rumble.
   */
  private ensureBrownBuffer(ctx: AudioContext): AudioBuffer {
    if (this.brownBuffer && this.brownBuffer.sampleRate === ctx.sampleRate) {
      return this.brownBuffer;
    }
    const seconds = 4.0;
    const fadeLen = Math.floor(ctx.sampleRate * 0.25);
    const len = Math.floor(ctx.sampleRate * seconds);
    const raw = new Float32Array(len + fadeLen);

    let last = 0;
    let peak = 0.001;
    for (let i = 0; i < raw.length; i++) {
      const white = Math.random() * 2 - 1;
      last = (last + 0.028 * white) / 1.028;
      raw[i] = last;
      const abs = Math.abs(last);
      if (abs > peak) peak = abs;
    }

    const buffer = ctx.createBuffer(1, len, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    const norm = 0.78 / peak;
    for (let i = 0; i < len; i++) {
      if (i < fadeLen) {
        const t = i / fadeLen;
        const fadeIn = Math.sin(t * Math.PI * 0.5);
        const fadeOut = Math.cos(t * Math.PI * 0.5);
        data[i] = (raw[i] * fadeIn + raw[len + i] * fadeOut) * norm;
      } else {
        data[i] = raw[i] * norm;
      }
    }
    this.brownBuffer = buffer;
    return buffer;
  }

  // ── Crossfading & Bed Lifecycle ───────────────────────────────────────────

  private desiredBedKey(): string | null {
    if (!this.prefs.enabled) return null;
    if (this.customTrackBuffer && this.customTrackUrl) {
      return `custom:${this.customTrackUrl}`;
    }
    if (this.resolvedPreset === "silent") return null;
    return `preset:${this.resolvedPreset}`;
  }

  private syncActiveBed() {
    if (!this.ctx || !this.bedInput) return;
    if (this.ctx.state !== "running") return;

    const targetKey = this.desiredBedKey();
    if (!targetKey) {
      if (this.activeBed) {
        this.fadeOutAndStopBed(this.activeBed, CROSSFADE_SECONDS);
        this.activeBed = null;
      }
      return;
    }

    if (this.activeBed && this.activeBed.key === targetKey && !this.activeBed.disposed) {
      return;
    }

    const oldBed = this.activeBed;
    const newBed = this.buildBed(this.ctx, this.bedInput, targetKey);
    this.activeBed = newBed;

    const now = this.ctx.currentTime;
    newBed.gain.gain.cancelScheduledValues(now);
    newBed.gain.gain.setValueAtTime(0.0001, now);
    newBed.gain.gain.linearRampToValueAtTime(1.0, now + CROSSFADE_SECONDS);

    if (oldBed) {
      this.fadeOutAndStopBed(oldBed, CROSSFADE_SECONDS);
    }
  }

  private fadeOutAndStopAllBeds(fadeSec: number) {
    if (this.activeBed) {
      this.fadeOutAndStopBed(this.activeBed, fadeSec);
      this.activeBed = null;
    }
  }

  private fadeOutAndStopBed(bed: ActiveBedHandle, fadeSec: number) {
    if (bed.disposed) return;
    for (const timerId of bed.timers) {
      window.clearTimeout(timerId);
    }
    bed.timers.length = 0;

    if (!this.ctx || this.ctx.state === "closed") {
      this.disposeBedNow(bed);
      return;
    }

    this.fadingBeds.add(bed);
    const now = this.ctx.currentTime;
    try {
      const currentVal = Math.max(0.0001, bed.gain.gain.value);
      bed.gain.gain.cancelScheduledValues(now);
      bed.gain.gain.setValueAtTime(currentVal, now);
      bed.gain.gain.linearRampToValueAtTime(0.0001, now + Math.max(0.05, fadeSec));
    } catch {
      // ignore scheduling error
    }

    window.setTimeout(() => {
      this.fadingBeds.delete(bed);
      this.disposeBedNow(bed);
    }, Math.ceil((fadeSec + 0.18) * 1000));
  }

  private disposeAllBedsImmediately() {
    if (this.activeBed) {
      this.disposeBedNow(this.activeBed);
      this.activeBed = null;
    }
    for (const bed of this.fadingBeds) {
      this.disposeBedNow(bed);
    }
    this.fadingBeds.clear();
  }

  private disposeBedNow(bed: ActiveBedHandle) {
    if (bed.disposed) return;
    bed.disposed = true;
    for (const timerId of bed.timers) {
      window.clearTimeout(timerId);
    }
    bed.timers.length = 0;
    for (const src of bed.sources) {
      try {
        src.stop();
      } catch {
        // already stopped
      }
    }
    for (const node of bed.nodes) {
      try {
        node.disconnect();
      } catch {
        // already disconnected
      }
    }
    try {
      bed.gain.disconnect();
    } catch {
      // ignore
    }
  }

  // ── Procedural Bed & Custom Track Builders ────────────────────────────────

  private buildBed(ctx: AudioContext, dest: GainNode, key: string): ActiveBedHandle {
    const bedGain = ctx.createGain();
    bedGain.gain.value = 0.0001;
    bedGain.connect(dest);

    const handle: ActiveBedHandle = {
      key,
      gain: bedGain,
      sources: [],
      nodes: [bedGain],
      timers: [],
      disposed: false,
    };

    if (key.startsWith("custom:") && this.customTrackBuffer) {
      const src = ctx.createBufferSource();
      src.buffer = this.customTrackBuffer;
      src.loop = true;
      src.connect(bedGain);
      src.start(ctx.currentTime);
      handle.sources.push(src);
      handle.nodes.push(src);
      return handle;
    }

    const preset = key.replace(/^preset:/, "") as TheaterAmbientPresetId;
    const pink = this.ensurePinkBuffer(ctx);
    const brown = this.ensureBrownBuffer(ctx);

    const addLoopNoise = (
      buffer: AudioBuffer,
      filterType: BiquadFilterType,
      freq: number,
      q: number,
      level: number,
      lfoOpts?: { rateHz: number; freqDepth?: number; gainDepth?: number },
    ) => {
      const src = ctx.createBufferSource();
      src.buffer = buffer;
      src.loop = true;

      const filter = ctx.createBiquadFilter();
      filter.type = filterType;
      filter.frequency.value = freq;
      filter.Q.value = q;

      const gain = ctx.createGain();
      gain.gain.value = level;

      src.connect(filter);
      filter.connect(gain);
      gain.connect(bedGain);

      if (lfoOpts) {
        const lfo = ctx.createOscillator();
        lfo.type = "sine";
        lfo.frequency.value = lfoOpts.rateHz;

        if (lfoOpts.freqDepth) {
          const depth = ctx.createGain();
          depth.gain.value = lfoOpts.freqDepth;
          lfo.connect(depth);
          depth.connect(filter.frequency);
          handle.nodes.push(depth);
        }
        if (lfoOpts.gainDepth) {
          const depth = ctx.createGain();
          depth.gain.value = lfoOpts.gainDepth;
          lfo.connect(depth);
          depth.connect(gain.gain);
          handle.nodes.push(depth);
        }

        lfo.start(ctx.currentTime);
        handle.sources.push(lfo);
        handle.nodes.push(lfo);
      }

      src.start(ctx.currentTime, Math.random() * 2.5);
      handle.sources.push(src);
      handle.nodes.push(src, filter, gain);
    };

    const scheduleAccentLoop = (minMs: number, maxMs: number, spawnAccent: () => void) => {
      const tick = () => {
        if (handle.disposed || this.ctx !== ctx) return;
        if (this.isAudiblyActive() && ctx.state === "running") {
          try {
            spawnAccent();
          } catch {
            // ignore transient scheduling errors
          }
        }
        const delay = minMs + Math.random() * (maxMs - minMs);
        const id = window.setTimeout(tick, delay);
        handle.timers.push(id);
      };
      const initialId = window.setTimeout(tick, minMs * 0.5 + Math.random() * minMs);
      handle.timers.push(initialId);
    };

    if (preset === "rain") {
      // Steady warm rain sheet + gentle breathing swell
      addLoopNoise(pink, "lowpass", 1450, 0.55, 0.34, {
        rateHz: 0.11,
        freqDepth: 220,
        gainDepth: 0.04,
      });
      // Distant eaves/patio low rumble
      addLoopNoise(brown, "lowpass", 240, 0.7, 0.42, {
        rateHz: 0.06,
        gainDepth: 0.05,
      });
      // Soft mid-air rain shimmer
      addLoopNoise(pink, "bandpass", 2200, 0.85, 0.09, {
        rateHz: 0.17,
        gainDepth: 0.02,
      });
      // Soft organic raindrop window-patter accents
      scheduleAccentLoop(220, 920, () => {
        const t = ctx.currentTime;
        const dropSrc = ctx.createBufferSource();
        dropSrc.buffer = pink;
        const bp = ctx.createBiquadFilter();
        bp.type = "bandpass";
        bp.frequency.setValueAtTime(1150 + Math.random() * 1350, t);
        bp.Q.setValueAtTime(3.6 + Math.random() * 2.4, t);
        const g = ctx.createGain();
        const peak = 0.035 + Math.random() * 0.045;
        g.gain.setValueAtTime(0.0001, t);
        g.gain.linearRampToValueAtTime(peak, t + 0.003);
        g.gain.exponentialRampToValueAtTime(0.0001, t + 0.028 + Math.random() * 0.022);
        dropSrc.connect(bp);
        bp.connect(g);
        g.connect(bedGain);
        dropSrc.start(t, Math.random() * 3.2, 0.06);
      });
      return handle;
    }

    if (preset === "hearth") {
      // Warm deep hearth draft & flame roar
      addLoopNoise(brown, "lowpass", 175, 0.8, 0.55, {
        rateHz: 0.19,
        freqDepth: 38,
        gainDepth: 0.09,
      });
      // Soft glowing ember air hiss
      addLoopNoise(pink, "bandpass", 640, 0.9, 0.11, {
        rateHz: 0.27,
        gainDepth: 0.03,
      });
      // Random warm wood crackle / resin pop accents
      scheduleAccentLoop(260, 1450, () => {
        const t = ctx.currentTime;
        const popCount = Math.random() < 0.35 ? 2 : 1;
        for (let k = 0; k < popCount; k++) {
          const offset = k * (0.018 + Math.random() * 0.035);
          const crackSrc = ctx.createBufferSource();
          crackSrc.buffer = pink;
          const bp = ctx.createBiquadFilter();
          bp.type = "bandpass";
          bp.frequency.setValueAtTime(1400 + Math.random() * 1700, t + offset);
          bp.Q.setValueAtTime(2.6 + Math.random() * 2.5, t + offset);
          const g = ctx.createGain();
          const amp = 0.06 + Math.random() * 0.085;
          g.gain.setValueAtTime(0.0001, t + offset);
          g.gain.linearRampToValueAtTime(amp, t + offset + 0.0018);
          g.gain.exponentialRampToValueAtTime(0.0001, t + offset + 0.011 + Math.random() * 0.012);
          crackSrc.connect(bp);
          bp.connect(g);
          g.connect(bedGain);
          crackSrc.start(t + offset, Math.random() * 3.2, 0.032);
        }
      });
      return handle;
    }

    if (preset === "tavern") {
      // Warm timber hall low air floor
      addLoopNoise(brown, "lowpass", 210, 0.75, 0.44, {
        rateHz: 0.14,
        gainDepth: 0.06,
      });
      // Distant muffled crowd resonance formant #1 (~310 Hz)
      addLoopNoise(pink, "bandpass", 310, 1.8, 0.22, {
        rateHz: 0.23,
        freqDepth: 65,
        gainDepth: 0.055,
      });
      // Distant muffled crowd resonance formant #2 (~640 Hz)
      addLoopNoise(pink, "bandpass", 640, 2.1, 0.13, {
        rateHz: 0.31,
        freqDepth: 110,
        gainDepth: 0.035,
      });
      // Occasional distant wooden mug / hearth clink accent
      scheduleAccentLoop(1600, 4200, () => {
        const t = ctx.currentTime;
        const src = ctx.createBufferSource();
        src.buffer = pink;
        const bp = ctx.createBiquadFilter();
        bp.type = "bandpass";
        bp.frequency.setValueAtTime(420 + Math.random() * 520, t);
        bp.Q.setValueAtTime(7.5, t);
        const g = ctx.createGain();
        g.gain.setValueAtTime(0.0001, t);
        g.gain.linearRampToValueAtTime(0.04 + Math.random() * 0.035, t + 0.004);
        g.gain.exponentialRampToValueAtTime(0.0001, t + 0.065);
        src.connect(bp);
        bp.connect(g);
        g.connect(bedGain);
        src.start(t, Math.random() * 3.2, 0.08);
      });
      return handle;
    }

    if (preset === "wind_forest") {
      // Deep mountain/forest air floor
      addLoopNoise(brown, "lowpass", 190, 0.7, 0.42, {
        rateHz: 0.07,
        gainDepth: 0.08,
      });
      // Sweeping resonant wind gusts through pines
      addLoopNoise(pink, "bandpass", 440, 2.3, 0.26, {
        rateHz: 0.085,
        freqDepth: 195,
        gainDepth: 0.095,
      });
      // Gentle upper foliage rustle
      addLoopNoise(pink, "bandpass", 1650, 1.1, 0.085, {
        rateHz: 0.13,
        freqDepth: 280,
        gainDepth: 0.035,
      });
      return handle;
    }

    // Default / "study": ultra-warm quiet midnight room & parchment air
    addLoopNoise(brown, "lowpass", 150, 0.7, 0.36, {
      rateHz: 0.05,
      gainDepth: 0.03,
    });
    addLoopNoise(pink, "bandpass", 420, 1.0, 0.055, {
      rateHz: 0.09,
      gainDepth: 0.015,
    });
    return handle;
  }
}

export const theaterAmbientAudio = new TheaterAmbientAudioEngine();
export type TheaterAmbientAudioController = TheaterAmbientAudioEngine;
