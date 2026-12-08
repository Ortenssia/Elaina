/**
 * Zero-asset synthesized Web Audio tactile storybook foley for 《妮可冒险谭》.
 * Uses a dedicated lightweight AudioContext isolated from TTS speech playback/leases.
 */

class TheaterFoleyEngine {
  private ctx: AudioContext | null = null;
  private noiseBuffer: AudioBuffer | null = null;
  private enabled = true;
  private lastQuillAt = 0;
  private lastTouchAt = 0;
  private lastClickAt = 0;

  setEnabled(on: boolean) {
    this.enabled = on;
  }

  isEnabled(): boolean {
    return this.enabled;
  }

  private ensureContext(): AudioContext | null {
    if (!this.enabled || typeof window === "undefined") return null;
    const AudioCtx =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return null;

    if (!this.ctx || this.ctx.state === "closed") {
      try {
        this.ctx = new AudioCtx();
        this.noiseBuffer = null;
      } catch {
        return null;
      }
    }
    if (this.ctx.state === "suspended") {
      void this.ctx.resume().catch(() => {});
    }
    return this.ctx;
  }

  private ensureNoiseBuffer(ctx: AudioContext): AudioBuffer {
    if (this.noiseBuffer && this.noiseBuffer.sampleRate === ctx.sampleRate) {
      return this.noiseBuffer;
    }
    const len = Math.floor(ctx.sampleRate * 0.35);
    const buffer = ctx.createBuffer(1, len, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < len; i++) {
      data[i] = Math.random() * 2 - 1;
    }
    this.noiseBuffer = buffer;
    return buffer;
  }

  /**
   * Tactile nib-landing-on-cotton-paper touch when focusing the quill stationery composer.
   * Pure filtered physical noise (muted surface contact + brief dry paper fiber settle),
   * avoiding any synthetic sine-wave beep.
   */
  playQuillTouch() {
    const nowMs = performance.now();
    if (nowMs - this.lastTouchAt < 90) return;
    this.lastTouchAt = nowMs;

    const ctx = this.ensureContext();
    if (!ctx) return;

    try {
      const t = ctx.currentTime;
      const noise = this.ensureNoiseBuffer(ctx);

      // Layer 1: very soft, dry nib-tip touch on thick cotton-rag paper (~16ms)
      const tapSrc = ctx.createBufferSource();
      tapSrc.buffer = noise;

      const tapFilter = ctx.createBiquadFilter();
      tapFilter.type = "bandpass";
      tapFilter.frequency.setValueAtTime(520, t);
      tapFilter.frequency.exponentialRampToValueAtTime(260, t + 0.016);
      tapFilter.Q.setValueAtTime(1.1, t);

      const tapGain = ctx.createGain();
      tapGain.gain.setValueAtTime(0.0001, t);
      tapGain.gain.linearRampToValueAtTime(0.026, t + 0.0025);
      tapGain.gain.exponentialRampToValueAtTime(0.0001, t + 0.018);

      tapSrc.connect(tapFilter);
      tapFilter.connect(tapGain);
      tapGain.connect(ctx.destination);
      tapSrc.start(t, Math.random() * 0.15, 0.022);

      // Layer 2: brief airy paper-grain settle as the quill rests into writing position (~42ms)
      const brushSrc = ctx.createBufferSource();
      brushSrc.buffer = noise;

      const brushFilter = ctx.createBiquadFilter();
      brushFilter.type = "bandpass";
      brushFilter.frequency.setValueAtTime(1650 + Math.random() * 350, t + 0.005);
      brushFilter.frequency.exponentialRampToValueAtTime(2250, t + 0.044);
      brushFilter.Q.setValueAtTime(2.1, t + 0.005);

      const brushGain = ctx.createGain();
      brushGain.gain.setValueAtTime(0.0001, t + 0.004);
      brushGain.gain.linearRampToValueAtTime(0.022, t + 0.012);
      brushGain.gain.exponentialRampToValueAtTime(0.0001, t + 0.048);

      brushSrc.connect(brushFilter);
      brushFilter.connect(brushGain);
      brushGain.connect(ctx.destination);
      brushSrc.start(t + 0.004, 0.08 + Math.random() * 0.16, 0.05);
    } catch {
      // Ignore silently.
    }
  }

  /** Soft feather-quill nib scratching across cotton-rag parchment (throttled for smooth typing). */
  playQuillScratch() {
    const nowMs = performance.now();
    if (nowMs - this.lastQuillAt < 58) return;
    this.lastQuillAt = nowMs;

    const ctx = this.ensureContext();
    if (!ctx) return;

    try {
      const t = ctx.currentTime;
      const src = ctx.createBufferSource();
      src.buffer = this.ensureNoiseBuffer(ctx);

      const filter = ctx.createBiquadFilter();
      filter.type = "bandpass";
      filter.frequency.setValueAtTime(2200 + Math.random() * 900, t);
      filter.Q.setValueAtTime(3.2, t);

      const gain = ctx.createGain();
      gain.gain.setValueAtTime(0.0001, t);
      gain.gain.linearRampToValueAtTime(0.032, t + 0.008);
      gain.gain.exponentialRampToValueAtTime(0.0001, t + 0.044);

      src.connect(filter);
      filter.connect(gain);
      gain.connect(ctx.destination);

      const offset = Math.random() * 0.22;
      src.start(t, offset, 0.05);
    } catch {
      // Ignore Web Audio policy/device glitches silently.
    }
  }

  /** Tactile cotton-rag page rustle for turning conversation pages or switching chapters. */
  playPageTurn(direction: "forward" | "back" = "forward") {
    const ctx = this.ensureContext();
    if (!ctx) return;

    try {
      const t = ctx.currentTime;
      const src = ctx.createBufferSource();
      src.buffer = this.ensureNoiseBuffer(ctx);

      const filter = ctx.createBiquadFilter();
      filter.type = "bandpass";
      if (direction === "forward") {
        filter.frequency.setValueAtTime(980, t);
        filter.frequency.exponentialRampToValueAtTime(420, t + 0.19);
      } else {
        filter.frequency.setValueAtTime(460, t);
        filter.frequency.exponentialRampToValueAtTime(920, t + 0.19);
      }
      filter.Q.setValueAtTime(1.4, t);

      const gain = ctx.createGain();
      gain.gain.setValueAtTime(0.0001, t);
      gain.gain.linearRampToValueAtTime(0.055, t + 0.045);
      gain.gain.exponentialRampToValueAtTime(0.0001, t + 0.21);

      src.connect(filter);
      filter.connect(gain);
      gain.connect(ctx.destination);
      src.start(t, 0, 0.22);
    } catch {
      // Ignore silently.
    }
  }

  /** Warm crimson wax-seal stamp thud + subtle antique-brass bell resonance on send. */
  playWaxSeal() {
    const ctx = this.ensureContext();
    if (!ctx) return;

    try {
      const t = ctx.currentTime;
      // Soft wooden desk/wax press thud
      const osc = ctx.createOscillator();
      osc.type = "sine";
      osc.frequency.setValueAtTime(162, t);
      osc.frequency.exponentialRampToValueAtTime(58, t + 0.11);

      const thudGain = ctx.createGain();
      thudGain.gain.setValueAtTime(0.095, t);
      thudGain.gain.exponentialRampToValueAtTime(0.0001, t + 0.13);

      osc.connect(thudGain);
      thudGain.connect(ctx.destination);
      osc.start(t);
      osc.stop(t + 0.14);

      // Gentle antique-gold two-note chime
      [523.25, 783.99].forEach((freq, idx) => {
        const bell = ctx.createOscillator();
        bell.type = "triangle";
        bell.frequency.setValueAtTime(freq, t + 0.04 + idx * 0.055);

        const bellGain = ctx.createGain();
        bellGain.gain.setValueAtTime(0.0001, t + 0.04 + idx * 0.055);
        bellGain.gain.linearRampToValueAtTime(0.024, t + 0.055 + idx * 0.055);
        bellGain.gain.exponentialRampToValueAtTime(0.0001, t + 0.36 + idx * 0.055);

        bell.connect(bellGain);
        bellGain.connect(ctx.destination);
        bell.start(t + 0.04 + idx * 0.055);
        bell.stop(t + 0.4 + idx * 0.055);
      });
    } catch {
      // Ignore silently.
    }
  }

  /** Crisp subtle brass/parchment tap for choices, buttons, ribbons, and toggles. */
  playClick(pitch: "soft" | "brass" = "soft") {
    const nowMs = performance.now();
    if (nowMs - this.lastClickAt < 45) return;
    this.lastClickAt = nowMs;

    const ctx = this.ensureContext();
    if (!ctx) return;

    try {
      const t = ctx.currentTime;
      const osc = ctx.createOscillator();
      osc.type = pitch === "brass" ? "triangle" : "sine";
      const baseFreq = pitch === "brass" ? 740 : 520;
      osc.frequency.setValueAtTime(baseFreq, t);
      osc.frequency.exponentialRampToValueAtTime(baseFreq * 0.56, t + 0.045);

      const gain = ctx.createGain();
      gain.gain.setValueAtTime(0.0001, t);
      gain.gain.linearRampToValueAtTime(pitch === "brass" ? 0.028 : 0.022, t + 0.006);
      gain.gain.exponentialRampToValueAtTime(0.0001, t + 0.055);

      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(t);
      osc.stop(t + 0.06);
    } catch {
      // Ignore silently.
    }
  }

  /** Gentle book-cover slide rustle when opening/closing 目录 or 回溯 drawers. */
  playDrawerRustle() {
    const ctx = this.ensureContext();
    if (!ctx) return;

    try {
      const t = ctx.currentTime;
      const src = ctx.createBufferSource();
      src.buffer = this.ensureNoiseBuffer(ctx);

      const filter = ctx.createBiquadFilter();
      filter.type = "lowpass";
      filter.frequency.setValueAtTime(860, t);
      filter.frequency.exponentialRampToValueAtTime(340, t + 0.12);

      const gain = ctx.createGain();
      gain.gain.setValueAtTime(0.0001, t);
      gain.gain.linearRampToValueAtTime(0.036, t + 0.025);
      gain.gain.exponentialRampToValueAtTime(0.0001, t + 0.13);

      src.connect(filter);
      filter.connect(gain);
      gain.connect(ctx.destination);
      src.start(t, 0.05, 0.14);
    } catch {
      // Ignore silently.
    }
  }

  dispose() {
    if (this.ctx && this.ctx.state !== "closed") {
      void this.ctx.close().catch(() => {});
    }
    this.ctx = null;
    this.noiseBuffer = null;
  }
}

export const theaterFoley = new TheaterFoleyEngine();
