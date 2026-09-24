import type { Pose, SampleInput } from './types';

export const REST_POSE: Readonly<Pose> = Object.freeze({
  headRoll: 0, headX: 0, headY: 0, bodyRoll: 0, breath: 0,
  gazeX: 0, gazeY: 0, eyeLeft: 1, eyeRight: 1, browLeft: 0, browRight: 0,
  mouth: 0, smile: 0, hair: 0,
});
const clamp = (x: number, a: number, b: number) => Math.min(b, Math.max(a, Number.isFinite(x) ? x : 0));
const smooth = (x: number) => { const t = clamp(x, 0, 1); return t * t * (3 - 2 * t); };
const envelope = (t: number, duration: number) => smooth(t / 0.16) * (1 - smooth((t - duration + 0.3) / 0.3));
const LIMITS: Record<keyof Pose, [number, number]> = {
  headRoll: [-0.09, 0.09], headX: [-3, 3], headY: [-4, 4], bodyRoll: [-0.012, 0.012],
  breath: [0, 1], gazeX: [-1, 1], gazeY: [-1, 1], eyeLeft: [0, 1.1], eyeRight: [0, 1.1],
  browLeft: [-2, 2], browRight: [-2, 2], mouth: [0, 1], smile: [0, 1], hair: [-5, 5],
};
export const SAMPLE_ACTIONS = ['nod', 'shake_head', 'tilt_head', 'wink', 'look_away', 'Tap'] as const;
type Action = typeof SAMPLE_ACTIONS[number];
function normalizeAction(name: string): Action | null {
  const key = name.replace(/^action_/, '');
  if (key === 'Flick') return 'shake_head';
  return (SAMPLE_ACTIONS as readonly string[]).includes(key) ? key as Action : null;
}

/** Pure local presentation state. No business state, wall clock or React updates. */
export class AnimationRuntime {
  pose: Pose = { ...REST_POSE };
  time = 0;
  actionCount = 0;
  unsupportedAction: string | null = null;
  private lastEventId: string | number | null = null;
  private active: { kind: Action; elapsed: number; duration: number } | null = null;
  private blinkAt = 2.8;
  private seed = 1234567;
  private random() { this.seed = (1664525 * this.seed + 1013904223) >>> 0; return this.seed / 4294967296; }

  playAction(id: string | number, name: string): boolean {
    if (id === this.lastEventId) return false;
    this.lastEventId = id;
    const kind = normalizeAction(name);
    if (!kind) {
      this.unsupportedAction = name === 'Idle' || name.startsWith('expr_') || name.startsWith('mood_') ? null : name;
      return false;
    }
    this.unsupportedAction = null;
    this.active = { kind, elapsed: 0, duration: kind === 'Tap' ? 1.65 : kind === 'wink' ? 0.75 : 1.25 };
    this.actionCount++;
    return true;
  }

  get activeAction() { return this.active?.kind ?? null; }

  step(deltaSeconds: number, input: SampleInput): Pose {
    // Bound resume gaps, then integrate fixed maximum steps for stable follow-through.
    let remaining = clamp(deltaSeconds, 0, 0.1);
    while (remaining > 0.0000001) {
      const dt = Math.min(remaining, 1 / 240);
      this.integrate(dt, input);
      remaining -= dt;
    }
    return { ...this.pose };
  }

  private integrate(dt: number, input: SampleInput) {
    this.time += dt;
    const target = { ...REST_POSE };
    target.breath = (1 - Math.cos(this.time * Math.PI * 2 / 4.6)) * 0.5;
    target.headY = -0.32 * target.breath;
    target.mouth = clamp(input.mouth, 0, 1);
    if (['Happy', 'Gentle', 'Proud', 'Smug', 'Teasing', 'Embarrassed'].includes(input.mood)) {
      target.smile = 1;
      target.browLeft = -0.5; target.browRight = -0.5;
    }
    if (['Angry', 'Annoyed', 'Sulking'].includes(input.mood)) {
      target.browLeft = 1; target.browRight = 1; target.eyeLeft = 0.85; target.eyeRight = 0.85;
    }
    if (['Sad', 'Tired', 'Depressed'].includes(input.mood)) {
      target.eyeLeft = 0.72; target.eyeRight = 0.72; target.headY = 0.8;
    }
    if (input.state === 'listening') target.headRoll = -0.025;
    if (input.state === 'thinking') {
      target.headRoll = 0.035; target.gazeX = 0.5; target.gazeY = -0.25;
      target.browLeft = -0.9;
    }
    if (input.state === 'reacting') { target.smile = 1; target.eyeLeft = 0.86; target.eyeRight = 0.86; }
    if (input.gaze) {
      target.gazeX = clamp(input.gaze.x, -1, 1); target.gazeY = clamp(input.gaze.y, -1, 1);
      target.headRoll += target.gazeX * 0.016; target.headX += target.gazeX * 0.8;
    }
    const blinkTime = this.time - this.blinkAt;
    if (blinkTime >= 0 && blinkTime < 0.24) {
      const closed = blinkTime < 0.065 ? smooth(blinkTime / 0.065)
        : 1 - smooth((blinkTime - 0.105) / 0.135);
      target.eyeLeft *= 1 - closed; target.eyeRight *= 1 - closed;
    } else if (blinkTime >= 0.24) this.blinkAt = this.time + 2.8 + this.random() * 2.8;
    if (this.active) {
      this.active.elapsed += dt;
      const { kind, elapsed: t, duration } = this.active;
      const weight = envelope(t, duration);
      if (kind === 'nod') target.headY += 2.5 * Math.sin(Math.PI * t / duration) * weight;
      if (kind === 'shake_head') { target.headX += 1.7 * Math.sin(4 * Math.PI * t / duration) * weight; target.headRoll += 0.035 * Math.sin(4 * Math.PI * t / duration) * weight; }
      if (kind === 'tilt_head') target.headRoll += 0.075 * weight;
      if (kind === 'look_away') { target.gazeX = -0.9 * weight; target.headRoll -= 0.03 * weight; }
      if (kind === 'wink') target.eyeLeft *= 1 - weight;
      if (kind === 'Tap') { target.headRoll -= 0.045 * weight; target.headY += 1.5 * weight; target.eyeLeft *= 1 - 0.9 * weight; target.eyeRight *= 1 - 0.9 * weight; target.smile = Math.max(target.smile, weight); }
      if (t >= duration) this.active = null;
    }
    for (const key of Object.keys(target) as (keyof Pose)[]) {
      if (key === 'hair') continue;
      if (input.overrides?.[key] !== undefined) target[key] = input.overrides[key]!;
      target[key] = clamp(target[key], ...LIMITS[key]);
      const tau = key.startsWith('eye') ? 0.014 : key === 'mouth' ? (target.mouth > this.pose.mouth ? 0.035 : 0.065) : 0.115;
      this.pose[key] += (target[key] - this.pose[key]) * (1 - Math.exp(-dt / tau));
    }
    const hairTarget = -this.pose.headRoll * 35 - this.pose.headX * 0.35;
    this.pose.hair += (hairTarget - this.pose.hair) * (1 - Math.exp(-dt / 0.24));
  }
}
