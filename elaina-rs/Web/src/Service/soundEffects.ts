let audioCtx: AudioContext | null = null;

function getAudioContext(): AudioContext {
  if (!audioCtx) {
    audioCtx = new (window.AudioContext || (window as any).webkitAudioContext)();
  }
  if (audioCtx.state === "suspended") {
    void audioCtx.resume();
  }
  return audioCtx;
}

// 1. Dice rolling sound: accelerating/decelerating clicks
export function playDiceRollSound() {
  try {
    const ctx = getAudioContext();
    const now = ctx.currentTime;
    
    // Simulate dice shaking and clattering: 10 quick ticks over 0.6 seconds
    const count = 10;
    for (let i = 0; i < count; i++) {
      // Exponentially increasing time gap to simulate deceleration
      const time = now + Math.pow(i / (count - 1), 1.8) * 0.6;
      
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      
      osc.connect(gain);
      gain.connect(ctx.destination);
      
      // Woody/hollow clatter sound: bandpass-like or high-mid pitch
      osc.type = "sine";
      osc.frequency.setValueAtTime(180 + Math.random() * 120, time);
      
      gain.gain.setValueAtTime(0.08, time);
      gain.gain.exponentialRampToValueAtTime(0.001, time + 0.04);
      
      osc.start(time);
      osc.stop(time + 0.05);
    }
  } catch (e) {
    console.debug("Failed to play dice sound:", e);
  }
}

// 2. Daybreak chime: A shimmering major-chord chime (C5, E5, G5, C6)
export function playDaybreakSound() {
  try {
    const ctx = getAudioContext();
    const now = ctx.currentTime;
    const notes = [523.25, 659.25, 783.99, 1046.50]; // C5, E5, G5, C6
    
    notes.forEach((freq, idx) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      
      osc.connect(gain);
      gain.connect(ctx.destination);
      
      osc.type = "triangle";
      osc.frequency.setValueAtTime(freq, now + idx * 0.08);
      
      const noteStart = now + idx * 0.08;
      gain.gain.setValueAtTime(0.0, now);
      gain.gain.setValueAtTime(0.12, noteStart);
      gain.gain.exponentialRampToValueAtTime(0.001, noteStart + 1.2);
      
      osc.start(noteStart);
      osc.stop(noteStart + 1.3);
    });
  } catch (e) {
    console.debug("Failed to play daybreak sound:", e);
  }
}

// 3. Nightfall sound: A deep minor-chord low rumble/ambient chord that fades (A2, C3, E3)
export function playNightfallSound() {
  try {
    const ctx = getAudioContext();
    const now = ctx.currentTime;
    const notes = [110.00, 130.81, 164.81]; // A2, C3, E3
    
    notes.forEach((freq) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      
      osc.connect(gain);
      gain.connect(ctx.destination);
      
      osc.type = "sine";
      osc.frequency.setValueAtTime(freq, now);
      
      gain.gain.setValueAtTime(0.18, now);
      gain.gain.linearRampToValueAtTime(0.001, now + 1.8);
      
      osc.start(now);
      osc.stop(now + 2.0);
    });
  } catch (e) {
    console.debug("Failed to play nightfall sound:", e);
  }
}

// 4. Click sound: A soft retro select click
export function playClickSound() {
  try {
    const ctx = getAudioContext();
    const now = ctx.currentTime;
    
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    
    osc.connect(gain);
    gain.connect(ctx.destination);
    
    osc.type = "sine";
    osc.frequency.setValueAtTime(800, now);
    osc.frequency.exponentialRampToValueAtTime(150, now + 0.04);
    
    gain.gain.setValueAtTime(0.06, now);
    gain.gain.exponentialRampToValueAtTime(0.001, now + 0.045);
    
    osc.start(now);
    osc.stop(now + 0.05);
  } catch (e) {
    console.debug("Failed to play click sound:", e);
  }
}
