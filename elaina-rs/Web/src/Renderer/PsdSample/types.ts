export type SampleState = 'idle' | 'listening' | 'thinking' | 'speaking' | 'reacting';
export type PartRole = 'fixed' | 'body' | 'neck' | 'head' | 'hairBack' | 'hairFront'
  | 'browLeft' | 'browRight' | 'eyeLeft' | 'eyeRight' | 'irisLeft' | 'irisRight'
  | 'lashLeft' | 'lashRight' | 'mouth';
export type Rect = [number, number, number, number];
export interface SampleLayer {
  name: string; filename: string; x: number; y: number; width: number; height: number;
  z_index: number; opacity?: number; blend_mode?: string;
}
export interface SampleProfile {
  version: number; id: string; modelName: string; outfitPath: string; cacheName: string;
  bounds: Rect; headPivot: [number, number]; bodyPivot: [number, number]; faceBounds: Rect;
  mouthBounds: Rect;
  eyes: Record<'left' | 'right', { bounds: Rect; closedBounds: Rect; angle: number }>;
  bindings: Record<string, PartRole>; faceSprites: string[];
}
export interface SampleManifest {
  available: true; profile: SampleProfile; layers: SampleLayer[];
  facial: Record<string, string>; artStatus: 'candidate' | 'missing'; artNotice: string;
}
export interface Pose {
  headRoll: number; headX: number; headY: number; bodyRoll: number; breath: number;
  gazeX: number; gazeY: number; eyeLeft: number; eyeRight: number;
  browLeft: number; browRight: number; mouth: number; smile: number; hair: number;
}
export interface SampleInput {
  state: SampleState; mood: string; mouth: number;
  gaze?: { x: number; y: number }; overrides?: Partial<Pose>;
}
export interface SampleHitRegion { name: string; x: number; y: number; width: number; height: number }
export interface SampleRenderer {
  draw(pose: Pose, debug?: boolean, portrait?: boolean): void;
  hitTest(x: number, y: number): string | null;
  regions(): SampleHitRegion[];
  destroy(): void;
}
