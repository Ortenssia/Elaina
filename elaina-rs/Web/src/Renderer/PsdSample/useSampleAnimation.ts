import { useEffect, useRef, useState, type RefObject } from 'react';
import { AnimationRuntime } from './AnimationRuntime';
import { loadSampleManifest, sampleBaseUrl } from './sampleAssets';
import type { SampleInput, SampleRenderer } from './types';
import type { MouthSignal } from '../../Service/mouthSignal';

export interface SampleOptions {
  input: SampleInput; action?: { id: string | number; name: string }; mouthSignal?: MouthSignal;
  paused?: boolean; speed?: number; portrait?: boolean; debug?: boolean; resolution?: number;
}
export function useSampleAnimation(canvasRef: RefObject<HTMLCanvasElement | null>, options: SampleOptions) {
  const optionsRef = useRef(options);
  optionsRef.current = options;
  const runtime = useRef(new AnimationRuntime());
  const renderer = useRef<SampleRenderer | null>(null);
  const gaze = useRef<{ x: number; y: number } | undefined>(undefined);
  const [status, setStatus] = useState<{ support: 'loading' | 'supported' | 'degraded'; reason: string }>({ support: 'loading', reason: '' });
  const advance = (dt: number) => {
    const current = optionsRef.current;
    const pose = runtime.current.step(dt, { ...current.input,
      mouth: current.mouthSignal?.read() ?? current.input.mouth,
      gaze: gaze.current ?? current.input.gaze });
    renderer.current?.draw(pose, current.debug, current.portrait);
    return pose;
  };
  const advanceRef = useRef(advance);
  advanceRef.current = advance;
  useEffect(() => {
    const action = options.action;
    if (action) runtime.current.playAction(action.id, action.name);
  }, [options.action?.id, options.action?.name]);
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const abort = new AbortController();
    let frame = 0;
    let ownedRenderer: SampleRenderer | null = null;
    setStatus({ support: 'loading', reason: '' });
    void (async () => {
      try {
        const manifest = await loadSampleManifest(abort.signal);
        const { createSampleRenderer } = await import('./PixiSampleRenderer');
        if (abort.signal.aborted) return;
        ownedRenderer = await createSampleRenderer(canvas, manifest, sampleBaseUrl(), abort.signal, optionsRef.current.resolution);
        if (abort.signal.aborted) { ownedRenderer.destroy(); return; }
        renderer.current = ownedRenderer;
        setStatus({ support: 'supported', reason: manifest.artStatus === 'candidate' ? '眼口使用原画参照生成的候选素材' : '候选眼口素材缺失，保留原图' });
        let last = performance.now();
        const tick = (now: number) => {
          if (abort.signal.aborted) return;
          const dt = optionsRef.current.paused || document.hidden ? 0 : Math.min(0.1, (now - last) / 1000) * (optionsRef.current.speed ?? 1);
          last = now;
          try { advanceRef.current(dt); }
          catch (error) {
            setStatus({ support: 'degraded', reason: String(error) });
            ownedRenderer?.destroy(); renderer.current = null;
            return;
          }
          frame = requestAnimationFrame(tick);
        };
        frame = requestAnimationFrame(tick);
      } catch (error) {
        if (!abort.signal.aborted) setStatus({ support: 'degraded', reason: String(error) });
      }
    })();
    const lost = (event: Event) => {
      event.preventDefault();
      cancelAnimationFrame(frame);
      setStatus({ support: 'degraded', reason: 'WebGL 上下文丢失，已停止样板渲染' });
      abort.abort();
      ownedRenderer?.destroy(); renderer.current = null;
    };
    canvas.addEventListener('webglcontextlost', lost);
    return () => {
      abort.abort(); cancelAnimationFrame(frame); canvas.removeEventListener('webglcontextlost', lost);
      ownedRenderer?.destroy();
      if (renderer.current === ownedRenderer) renderer.current = null;
    };
  }, [canvasRef, options.resolution]);
  return { status, runtime, renderer, gaze, advance };
}
