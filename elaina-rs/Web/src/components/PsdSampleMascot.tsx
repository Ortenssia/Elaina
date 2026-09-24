import { useEffect, useRef } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { PhysicalPosition } from '@tauri-apps/api/dpi';
import { useSampleAnimation } from '../Renderer/PsdSample/useSampleAnimation';
import { syncRenderObject } from '../Renderer/RenderObjectSync';
import type { SampleState } from '../Renderer/PsdSample/types';
import type { MascotCanvasProps } from './MascotCanvas';

interface Props extends MascotCanvasProps { state: SampleState; onFallback: (reason: string) => void }
export default function PsdSampleMascot({ mood = 'Normal', motionGroup = 'Idle', motionRevision = 0,
  mouthSignal, renderScale = 2, state, onPartClick, onHoverChange, onFallback }: Props) {
  const canvas = useRef<HTMLCanvasElement | null>(null);
  const sample = useSampleAnimation(canvas, { input: { state, mood, mouth: 0 }, mouthSignal,
    action: { id: motionRevision, name: motionGroup }, resolution: renderScale });
  const drag = useRef<{ pointer: number; x: number; y: number; windowX: number; windowY: number; scale: number; moved: boolean } | null>(null);
  const pending = useRef<number | null>(null);
  useEffect(() => {
    if (sample.status.support === 'degraded') onFallback(sample.status.reason);
  }, [sample.status, onFallback]);
  useEffect(() => {
    if (sample.status.support !== 'supported') return;
    const interval = window.setInterval(() => {
      const rect = canvas.current?.getBoundingClientRect();
      if (!rect) return;
      const regions = sample.renderer.current?.regions().map(region => ({ id: region.name,
        bounds: { x: rect.left + region.x, y: rect.top + region.y, width: region.width, height: region.height },
        behavior: 'interactive' as const })) ?? [];
      syncRenderObject('renderer.mascot', true, 10, { x: rect.left, y: rect.top, width: rect.width, height: rect.height }, regions);
    }, 250);
    return () => { clearInterval(interval); syncRenderObject('renderer.mascot', false, 10, null, []); };
  }, [sample.status.support, sample.renderer]);
  useEffect(() => () => { pending.current = null; }, []);
  return <div className="relative w-full h-full" data-mascot-renderer="psd-sample" data-support={sample.status.support}>
    <canvas ref={canvas} className="w-full h-full cursor-pointer pointer-events-auto" style={{ touchAction: 'none' }}
      onPointerEnter={() => onHoverChange?.(true)}
      onPointerLeave={() => { sample.gaze.current = undefined; onHoverChange?.(false); }}
      onPointerDown={async event => {
        if (event.button !== 0) return;
        const target = event.currentTarget;
        const pointer = event.pointerId;
        const x = event.screenX, y = event.screenY;
        pending.current = pointer;
        try {
          const appWindow = getCurrentWindow();
          const [position, scale] = await Promise.all([appWindow.outerPosition(), appWindow.scaleFactor()]);
          if (pending.current !== pointer || !target.isConnected) return;
          target.setPointerCapture(pointer);
          drag.current = { pointer, x, y, windowX: position.x, windowY: position.y, scale, moved: false };
        } catch (error) { console.warn('Sample pointer capture unavailable', error); }
      }}
      onPointerMove={event => {
        const rect = event.currentTarget.getBoundingClientRect();
        sample.gaze.current = { x: Math.max(-1, Math.min(1, (event.clientX - rect.left - rect.width / 2) / (rect.width / 2))),
          y: Math.max(-1, Math.min(1, (event.clientY - rect.top - rect.height * 0.14) / (rect.height * 0.35))) };
        const active = drag.current;
        if (!active || active.pointer !== event.pointerId) return;
        const dx = event.screenX - active.x, dy = event.screenY - active.y;
        if (!active.moved && Math.hypot(dx, dy) <= 5) return;
        active.moved = true;
        void getCurrentWindow().setPosition(new PhysicalPosition(Math.round(active.windowX + dx * active.scale), Math.round(active.windowY + dy * active.scale))).catch(console.warn);
      }}
      onPointerUp={event => {
        pending.current = null;
        const active = drag.current; drag.current = null;
        if (event.currentTarget.hasPointerCapture(event.pointerId)) event.currentTarget.releasePointerCapture(event.pointerId);
        if (active?.moved) return;
        const rect = event.currentTarget.getBoundingClientRect();
        const part = sample.renderer.current?.hitTest(event.clientX - rect.left, event.clientY - rect.top);
        if (part) {
          sample.runtime.current.playAction(`pointer-${performance.now()}`, 'Tap');
          onPartClick?.(part);
        }
      }}
      onPointerCancel={() => { pending.current = null; drag.current = null; }} />
    {sample.status.support === 'loading' && <span className="absolute bottom-4 inset-x-0 text-center text-xs text-purple-300">正在加载角色动画样板…</span>}
  </div>;
}
