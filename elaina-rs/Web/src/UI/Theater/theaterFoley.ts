/**
 * Extensible Tactile Acoustic Foley & Sound-Pack Engine for 《妮可冒险谭》.
 *
 * Design principles:
 * 1. Dedicated lightweight AudioContext isolated from TTS speech playback/leases;
 *    never instantiated when muted (`profile === "silent"` or `volume <= 0`).
 * 2. Two-tier cue playback:
 *    - Tier 1: Real decoded audio samples (`.wav` / `.ogg` / `.mp3`) from registered
 *      Sound Packs or user-loaded custom cue overrides, played with subtle ±2.5%
 *      playbackRate humanization.
 *    - Tier 2: Physical acoustic modal + Paul Kellet Pink/Brown-Noise synthesis routed
 *      through a warm master bus (low-shelf warmth + 4.6 kHz anti-harshness rolloff +
 *      soft dynamics compressor). Zero bare sine/triangle plastic beeps and zero
 *      harsh white-noise typing static.
 */

export type TheaterFoleyCueId =
  | "click_soft"
  | "click_primary"
  | "page_forward"
  | "page_back"
  | "seal"
  | "drawer"
  | "quill_touch"
  | "quill_scratch";

export type TheaterFoleyProfileId = "study" | "minimal" | "silent" | (string & {});

export interface TheaterFoleyPack {
  id: string;
  label: string;
  description: string;
  /** Optional real audio samples (decoded `AudioBuffer`) keyed by cue ID. */
  samples?: Partial<Record<TheaterFoleyCueId, AudioBuffer>>;
  /** Optional per-cue gain multipliers (`0` disables that cue in this pack). */
  cueGains?: Partial<Record<TheaterFoleyCueId, number>>;
}

export interface TheaterFoleyConfig {
  profile: TheaterFoleyProfileId;
  /** Master volume in `0.0..=1.0` */
  volume: number;
}

export const BUILTIN_FOLEY_PROFILES: Array<{
  id: "study" | "minimal" | "silent";
  label: string;
  hint: string;
}> = [
  {
    id: "study",
    label: "实木书房",
    hint: "温润胡桃木轻触、三段棉纸翻页与沉稳木印（打字静音无底噪）",
  },
  {
    id: "minimal",
    label: "极简轻触",
    hint: "仅保留极克制的木质轻点与发送落印，翻页与抽屉静默",
  },
  {
    id: "silent",
    label: "静音",
    hint: "完全关闭剧场交互音效，零音频上下文占用",
  },
];

const BUILTIN_PACKS: Record<string, TheaterFoleyPack> = {
  study: {
    id: "study",
    label: "实木书房",
    description: "胡桃木轻触 + 棉纸翻页 + 沉稳木印（默认关闭打字噪点）",
    cueGains: {
      click_soft: 0.85,
      click_primary: 0.95,
      page_forward: 0.9,
      page_back: 0.85,
      seal: 1.0,
      drawer: 0.72,
      quill_touch: 0.55,
      quill_scratch: 0,
    },
  },
  minimal: {
    id: "minimal",
    label: "极简轻触",
    description: "仅保留最轻柔的按钮触感与发送落印",
    cueGains: {
      click_soft: 0.58,
      click_primary: 0.72,
      page_forward: 0,
      page_back: 0,
      seal: 0.78,
      drawer: 0,
      quill_touch: 0,
      quill_scratch: 0,
    },
  },
  silent: {
    id: "silent",
    label: "静音",
    description: "关闭全部交互音效",
    cueGains: {
      click_soft: 0,
      click_primary: 0,
      page_forward: 0,
      page_back: 0,
      seal: 0,
      drawer: 0,
      quill_touch: 0,
      quill_scratch: 0,
    },
  },
};

function clamp01(v: number): number {
  if (!Number.isFinite(v)) return 0.65;
  return Math.max(0, Math.min(1, v));
}

class TheaterFoleyEngine {
  private ctx: AudioContext | null = null;
  private masterInput: GainNode | null = null;
  private masterGain: GainNode | null = null;
  private pinkBuffer: AudioBuffer | null = null;
  private brownBuffer: AudioBuffer | null = null;

  private packs = new Map<string, TheaterFoleyPack>(Object.entries(BUILTIN_PACKS));
  private customCueSamples = new Map<TheaterFoleyCueId, { buffer: AudioBuffer; name: string }>();

  private profile: TheaterFoleyProfileId = "study";
  private volume = 0.65;
  private enabled = true;

  private lastCueAt = new Map<TheaterFoleyCueId, number>();

  setEnabled(on: boolean) {
    this.enabled = on;
    this.syncMasterGain();
  }

  isEnabled(): boolean {
    return this.enabled && this.profile !== "silent" && this.volume > 0.005;
  }

  setConfig(config: Partial<TheaterFoleyConfig>) {
    if (typeof config.profile === "string" && config.profile.trim()) {
      this.profile = config.profile.trim();
    }
    if (typeof config.volume === "number") {
      this.volume = clamp01(config.volume);
    }
    this.syncMasterGain();
  }

  getConfig(): TheaterFoleyConfig {
    return { profile: this.profile, volume: this.volume };
  }

  /** Register a custom or theme-specific Sound Pack for future extensions. */
  registerPack(pack: TheaterFoleyPack) {
    this.packs.set(pack.id, pack);
  }

  listPacks(): TheaterFoleyPack[] {
    return Array.from(this.packs.values());
  }

  /** Load a pack of real `.wav`/`.ogg`/`.mp3` audio files from URLs into decoded AudioBuffers. */
  async loadSamplePackFromUrls(
    id: string,
    label: string,
    cueUrls: Partial<Record<TheaterFoleyCueId, string>>,
    description = "自定义采样音色包",
  ): Promise<TheaterFoleyPack> {
    const ctx = this.ensureContext(true);
    const samples: Partial<Record<TheaterFoleyCueId, AudioBuffer>> = {};
    if (ctx) {
      await Promise.all(
        (Object.entries(cueUrls) as Array<[TheaterFoleyCueId, string | undefined]>).map(
          async ([cue, url]) => {
            if (!url) return;
            try {
              const resp = await fetch(url);
              if (!resp.ok) return;
              const arr = await resp.arrayBuffer();
              samples[cue] = await ctx.decodeAudioData(arr.slice(0));
            } catch {
              // Gracefully fall back to physical synthesis for missing/corrupt files
            }
          },
        ),
      );
    }
    const pack: TheaterFoleyPack = { id, label, description, samples };
    this.registerPack(pack);
    return pack;
  }

  /** Load a single user-supplied `.wav`/`.ogg`/`.mp3` sample to override a specific cue live. */
  async loadCustomSample(
    cue: TheaterFoleyCueId,
    arrayBuffer: ArrayBuffer,
    filename: string,
  ): Promise<boolean> {
    const ctx = this.ensureContext(true);
    if (!ctx) return false;
    try {
      const decoded = await ctx.decodeAudioData(arrayBuffer.slice(0));
      this.customCueSamples.set(cue, { buffer: decoded, name: filename });
      return true;
    } catch {
      return false;
    }
  }

  clearCustomSample(cue: TheaterFoleyCueId) {
    this.customCueSamples.delete(cue);
  }

  getCustomSampleNames(): Partial<Record<TheaterFoleyCueId, string>> {
    const out: Partial<Record<TheaterFoleyCueId, string>> = {};
    for (const [cue, entry] of this.customCueSamples.entries()) {
      out[cue] = entry.name;
    }
    return out;
  }

  private syncMasterGain() {
    if (!this.ctx || !this.masterGain) return;
    const effective = this.isEnabled() ? this.volume * 0.92 : 0;
    try {
      this.masterGain.gain.setTargetAtTime(effective, this.ctx.currentTime, 0.015);
    } catch {
      this.masterGain.gain.value = effective;
    }
  }

  private ensureContext(forceForDecode = false): AudioContext | null {
    if (!forceForDecode && !this.isEnabled()) return null;
    if (typeof window === "undefined") return null;

    const AudioCtx =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return null;

    if (!this.ctx || this.ctx.state === "closed") {
      try {
        const ctx = new AudioCtx();
        const input = ctx.createGain();
        input.gain.value = 1.0;

        // Warm acoustic room bus: subtle low-shelf body + smooth 4.6 kHz anti-harshness rolloff
        const warmShelf = ctx.createBiquadFilter();
        warmShelf.type = "lowshelf";
        warmShelf.frequency.value = 220;
        warmShelf.gain.value = 2.4;

        const airCut = ctx.createBiquadFilter();
        airCut.type = "lowpass";
        airCut.frequency.value = 4600;
        airCut.Q.value = 0.65;

        const compressor = ctx.createDynamicsCompressor();
        compressor.threshold.value = -14;
        compressor.knee.value = 12;
        compressor.ratio.value = 3;
        compressor.attack.value = 0.002;
        compressor.release.value = 0.08;

        const master = ctx.createGain();
        master.gain.value = this.isEnabled() ? this.volume * 0.92 : 0;

        input.connect(warmShelf);
        warmShelf.connect(airCut);
        airCut.connect(compressor);
        compressor.connect(master);
        master.connect(ctx.destination);

        this.ctx = ctx;
        this.masterInput = input;
        this.masterGain = master;
        this.pinkBuffer = null;
        this.brownBuffer = null;
      } catch {
        return null;
      }
    }

    if (this.ctx.state === "suspended" && !forceForDecode) {
      void this.ctx.resume().catch(() => {});
    }
    return this.ctx;
  }

  /** Paul Kellet 7-pole Pink Noise (-3 dB/oct): natural organic texture without harsh treble hiss. */
  private ensurePinkBuffer(ctx: AudioContext): AudioBuffer {
    if (this.pinkBuffer && this.pinkBuffer.sampleRate === ctx.sampleRate) {
      return this.pinkBuffer;
    }
    const len = Math.floor(ctx.sampleRate * 0.55);
    const buffer = ctx.createBuffer(1, len, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    let b0 = 0;
    let b1 = 0;
    let b2 = 0;
    let b3 = 0;
    let b4 = 0;
    let b5 = 0;
    let b6 = 0;
    let peak = 0.001;
    for (let i = 0; i < len; i++) {
      const white = Math.random() * 2 - 1;
      b0 = 0.99886 * b0 + white * 0.0555179;
      b1 = 0.99332 * b1 + white * 0.0750759;
      b2 = 0.96900 * b2 + white * 0.1538520;
      b3 = 0.86650 * b3 + white * 0.3104856;
      b4 = 0.55000 * b4 + white * 0.5329522;
      b5 = -0.7616 * b5 - white * 0.0168980;
      const sample = b0 + b1 + b2 + b3 + b4 + b5 + b6 + white * 0.5362;
      b6 = white * 0.115926;
      data[i] = sample;
      const abs = Math.abs(sample);
      if (abs > peak) peak = abs;
    }
    const norm = 0.85 / peak;
    for (let i = 0; i < len; i++) data[i] *= norm;
    this.pinkBuffer = buffer;
    return buffer;
  }

  /** Leaky-integrator Brown Noise (-6 dB/oct): warm cotton-paper air & wooden contact body. */
  private ensureBrownBuffer(ctx: AudioContext): AudioBuffer {
    if (this.brownBuffer && this.brownBuffer.sampleRate === ctx.sampleRate) {
      return this.brownBuffer;
    }
    const len = Math.floor(ctx.sampleRate * 0.55);
    const buffer = ctx.createBuffer(1, len, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    let last = 0;
    let peak = 0.001;
    for (let i = 0; i < len; i++) {
      const white = Math.random() * 2 - 1;
      last = (last + 0.035 * white) / 1.035;
      data[i] = last;
      const abs = Math.abs(last);
      if (abs > peak) peak = abs;
    }
    const norm = 0.85 / peak;
    for (let i = 0; i < len; i++) data[i] *= norm;
    this.brownBuffer = buffer;
    return buffer;
  }

  private resolveCueGain(cue: TheaterFoleyCueId, bypassProfileMute = false): number {
    if (bypassProfileMute) return 1.0;
    const pack = this.packs.get(this.profile) ?? BUILTIN_PACKS.study;
    const g = pack.cueGains?.[cue];
    return typeof g === "number" ? g : 1.0;
  }

  private resolveSampleBuffer(cue: TheaterFoleyCueId): AudioBuffer | null {
    const custom = this.customCueSamples.get(cue);
    if (custom) return custom.buffer;
    const pack = this.packs.get(this.profile);
    return pack?.samples?.[cue] ?? null;
  }

  /** Play any registered cue by ID (used directly by preview buttons and future extensions). */
  playCue(cue: TheaterFoleyCueId, opts?: { throttleMs?: number; forcePreview?: boolean }) {
    const throttleMs = opts?.throttleMs ?? 0;
    if (throttleMs > 0) {
      const nowMs = performance.now();
      const prev = this.lastCueAt.get(cue) ?? 0;
      if (nowMs - prev < throttleMs) return;
      this.lastCueAt.set(cue, nowMs);
    }

    const cueGain = this.resolveCueGain(cue, Boolean(opts?.forcePreview));
    if (cueGain <= 0.001) return;

    const ctx = this.ensureContext(Boolean(opts?.forcePreview));
    if (!ctx || !this.masterInput) return;
    if (this.masterGain) {
      const now = ctx.currentTime;
      this.masterGain.gain.cancelScheduledValues(now);
      if (opts?.forcePreview) {
        const previewLevel = Math.max(0.45, this.volume * 0.92);
        this.masterGain.gain.setValueAtTime(previewLevel, now);
        if (!this.isEnabled()) {
          // Return master bus cleanly to silence after one-shot audition
          this.masterGain.gain.setTargetAtTime(0, now + 0.55, 0.03);
        }
      } else {
        this.masterGain.gain.setValueAtTime(this.isEnabled() ? this.volume * 0.92 : 0, now);
      }
    }

    try {
      const sample = this.resolveSampleBuffer(cue);
      if (sample) {
        this.playDecodedSample(ctx, sample, cueGain);
        return;
      }
      this.synthesizePhysicalCue(ctx, cue, cueGain);
    } catch {
      // Never allow Web Audio errors to interrupt UI interaction.
    }
  }

  private playDecodedSample(ctx: AudioContext, buffer: AudioBuffer, gainScale: number) {
    if (!this.masterInput) return;
    const t = ctx.currentTime;
    const src = ctx.createBufferSource();
    src.buffer = buffer;
    // Subtle ±2.5% micro-detune prevents mechanical machine-gun effect on repeated clicks
    src.playbackRate.setValueAtTime(0.975 + Math.random() * 0.05, t);

    const g = ctx.createGain();
    g.gain.setValueAtTime(gainScale * 0.65, t);

    src.connect(g);
    g.connect(this.masterInput);
    src.start(t);
  }

  private synthesizePhysicalCue(ctx: AudioContext, cue: TheaterFoleyCueId, scale: number) {
    if (!this.masterInput) return;
    const dest = this.masterInput;
    const t = ctx.currentTime;
    const jitter = 0.96 + Math.random() * 0.08;

    if (cue === "click_soft" || cue === "click_primary") {
      const pink = this.ensurePinkBuffer(ctx);
      const isPrimary = cue === "click_primary";

      // Layer 1: dry fingertip-on-walnut contact transient (7-10ms, zero musical pitch)
      const hitSrc = ctx.createBufferSource();
      hitSrc.buffer = pink;
      const hitBp = ctx.createBiquadFilter();
      hitBp.type = "bandpass";
      hitBp.frequency.setValueAtTime((isPrimary ? 1580 : 1080) * jitter, t);
      hitBp.Q.setValueAtTime(isPrimary ? 1.25 : 1.0, t);

      const hitGain = ctx.createGain();
      hitGain.gain.setValueAtTime(0.0001, t);
      hitGain.gain.linearRampToValueAtTime((isPrimary ? 0.14 : 0.105) * scale, t + 0.0012);
      hitGain.gain.exponentialRampToValueAtTime(0.0001, t + (isPrimary ? 0.014 : 0.011));

      hitSrc.connect(hitBp);
      hitBp.connect(hitGain);
      hitGain.connect(dest);
      hitSrc.start(t, Math.random() * 0.35, 0.02);

      // Layer 2: damped wooden body modal impulse (resonant bandpass excited by 3ms burst)
      const bodySrc = ctx.createBufferSource();
      bodySrc.buffer = pink;
      const bodyBp = ctx.createBiquadFilter();
      bodyBp.type = "bandpass";
      bodyBp.frequency.setValueAtTime((isPrimary ? 295 : 340) * jitter, t);
      bodyBp.Q.setValueAtTime(6.8, t);

      const bodyGain = ctx.createGain();
      bodyGain.gain.setValueAtTime(0.0001, t);
      bodyGain.gain.linearRampToValueAtTime((isPrimary ? 0.19 : 0.13) * scale, t + 0.0018);
      bodyGain.gain.exponentialRampToValueAtTime(0.0001, t + (isPrimary ? 0.026 : 0.02));

      bodySrc.connect(bodyBp);
      bodyBp.connect(bodyGain);
      bodyGain.connect(dest);
      bodySrc.start(t, Math.random() * 0.35, 0.032);
      return;
    }

    if (cue === "page_forward" || cue === "page_back") {
      const pink = this.ensurePinkBuffer(ctx);
      const brown = this.ensureBrownBuffer(ctx);
      const forward = cue === "page_forward";

      // Phase 1: gentle thumb catch on cotton paper edge (0..28ms)
      const edgeSrc = ctx.createBufferSource();
      edgeSrc.buffer = pink;
      const edgeBp = ctx.createBiquadFilter();
      edgeBp.type = "bandpass";
      edgeBp.frequency.setValueAtTime(1280 * jitter, t);
      edgeBp.Q.setValueAtTime(1.4, t);
      const edgeGain = ctx.createGain();
      edgeGain.gain.setValueAtTime(0.0001, t);
      edgeGain.gain.linearRampToValueAtTime(0.036 * scale, t + 0.008);
      edgeGain.gain.exponentialRampToValueAtTime(0.0001, t + 0.03);
      edgeSrc.connect(edgeBp);
      edgeBp.connect(edgeGain);
      edgeGain.connect(dest);
      edgeSrc.start(t, Math.random() * 0.3, 0.036);

      // Phase 2: warm cotton sheet air arc (16..150ms, smooth low-mid brown noise)
      const airSrc = ctx.createBufferSource();
      airSrc.buffer = brown;
      const airLp = ctx.createBiquadFilter();
      airLp.type = "lowpass";
      airLp.frequency.setValueAtTime((forward ? 780 : 420) * jitter, t + 0.014);
      airLp.frequency.exponentialRampToValueAtTime((forward ? 340 : 720) * jitter, t + 0.145);
      airLp.Q.setValueAtTime(0.9, t + 0.014);

      const airGain = ctx.createGain();
      airGain.gain.setValueAtTime(0.0001, t + 0.014);
      airGain.gain.linearRampToValueAtTime(0.115 * scale, t + 0.062);
      airGain.gain.exponentialRampToValueAtTime(0.0001, t + 0.155);

      airSrc.connect(airLp);
      airLp.connect(airGain);
      airGain.connect(dest);
      airSrc.start(t + 0.014, Math.random() * 0.25, 0.16);

      // Phase 3: soft sheet settle pat on opposite page (118..162ms)
      const patSrc = ctx.createBufferSource();
      patSrc.buffer = brown;
      const patLp = ctx.createBiquadFilter();
      patLp.type = "lowpass";
      patLp.frequency.setValueAtTime(215 * jitter, t + 0.118);
      const patGain = ctx.createGain();
      patGain.gain.setValueAtTime(0.0001, t + 0.118);
      patGain.gain.linearRampToValueAtTime(0.085 * scale, t + 0.128);
      patGain.gain.exponentialRampToValueAtTime(0.0001, t + 0.168);

      patSrc.connect(patLp);
      patLp.connect(patGain);
      patGain.connect(dest);
      patSrc.start(t + 0.118, Math.random() * 0.25, 0.055);
      return;
    }

    if (cue === "seal") {
      // Grounded mahogany wax-seal press on parchment desk (zero electronic chime!)
      const pink = this.ensurePinkBuffer(ctx);
      const brown = this.ensureBrownBuffer(ctx);

      // Layer 1: deep damped mahogany desk resonance (112 Hz + 230 Hz modes)
      for (const [freq, q, amp, decay] of [
        [114, 4.2, 0.28, 0.085],
        [232, 5.2, 0.13, 0.055],
      ] as const) {
        const src = ctx.createBufferSource();
        src.buffer = pink;
        const bp = ctx.createBiquadFilter();
        bp.type = "bandpass";
        bp.frequency.setValueAtTime(freq * jitter, t);
        bp.Q.setValueAtTime(q, t);

        const g = ctx.createGain();
        g.gain.setValueAtTime(0.0001, t);
        g.gain.linearRampToValueAtTime(amp * scale, t + 0.003);
        g.gain.exponentialRampToValueAtTime(0.0001, t + decay);

        src.connect(bp);
        bp.connect(g);
        g.connect(dest);
        src.start(t, Math.random() * 0.3, decay + 0.015);
      }

      // Layer 2: subtle parchment/wax compression texture (10..55ms)
      const pressSrc = ctx.createBufferSource();
      pressSrc.buffer = brown;
      const pressBp = ctx.createBiquadFilter();
      pressBp.type = "bandpass";
      pressBp.frequency.setValueAtTime(480 * jitter, t + 0.008);
      pressBp.Q.setValueAtTime(1.1, t + 0.008);

      const pressGain = ctx.createGain();
      pressGain.gain.setValueAtTime(0.0001, t + 0.008);
      pressGain.gain.linearRampToValueAtTime(0.065 * scale, t + 0.02);
      pressGain.gain.exponentialRampToValueAtTime(0.0001, t + 0.058);

      pressSrc.connect(pressBp);
      pressBp.connect(pressGain);
      pressGain.connect(dest);
      pressSrc.start(t + 0.008, Math.random() * 0.25, 0.06);
      return;
    }

    if (cue === "drawer") {
      const brown = this.ensureBrownBuffer(ctx);
      const src = ctx.createBufferSource();
      src.buffer = brown;
      const lp = ctx.createBiquadFilter();
      lp.type = "lowpass";
      lp.frequency.setValueAtTime(560 * jitter, t);
      lp.frequency.exponentialRampToValueAtTime(220 * jitter, t + 0.115);

      const g = ctx.createGain();
      g.gain.setValueAtTime(0.0001, t);
      g.gain.linearRampToValueAtTime(0.08 * scale, t + 0.024);
      g.gain.exponentialRampToValueAtTime(0.0001, t + 0.125);

      src.connect(lp);
      lp.connect(g);
      g.connect(dest);
      src.start(t, Math.random() * 0.25, 0.135);
      return;
    }

    if (cue === "quill_touch" || cue === "quill_scratch") {
      const brown = this.ensureBrownBuffer(ctx);
      const src = ctx.createBufferSource();
      src.buffer = brown;
      const bp = ctx.createBiquadFilter();
      bp.type = "bandpass";
      bp.frequency.setValueAtTime((cue === "quill_touch" ? 460 : 720) * jitter, t);
      bp.Q.setValueAtTime(1.2, t);

      const g = ctx.createGain();
      g.gain.setValueAtTime(0.0001, t);
      g.gain.linearRampToValueAtTime(0.042 * scale, t + 0.003);
      g.gain.exponentialRampToValueAtTime(0.0001, t + 0.022);

      src.connect(bp);
      bp.connect(g);
      g.connect(dest);
      src.start(t, Math.random() * 0.3, 0.028);
    }
  }

  // ── Backward-compatible semantic triggers used across Theater UI ──────────

  playQuillTouch() {
    this.playCue("quill_touch", { throttleMs: 110 });
  }

  playQuillScratch() {
    this.playCue("quill_scratch", { throttleMs: 75 });
  }

  playPageTurn(direction: "forward" | "back" = "forward") {
    this.playCue(direction === "back" ? "page_back" : "page_forward", { throttleMs: 90 });
  }

  playWaxSeal() {
    this.playCue("seal", { throttleMs: 80 });
  }

  playClick(pitch: "soft" | "brass" = "soft") {
    this.playCue(pitch === "brass" ? "click_primary" : "click_soft", { throttleMs: 42 });
  }

  playDrawerRustle() {
    this.playCue("drawer", { throttleMs: 80 });
  }

  dispose() {
    if (this.ctx && this.ctx.state !== "closed") {
      void this.ctx.close().catch(() => {});
    }
    this.ctx = null;
    this.masterInput = null;
    this.masterGain = null;
    this.pinkBuffer = null;
    this.brownBuffer = null;
  }
}

export const theaterFoley = new TheaterFoleyEngine();
