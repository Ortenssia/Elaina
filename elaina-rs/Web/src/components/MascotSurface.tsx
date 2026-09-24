import { useCallback, useState } from 'react';
import MascotCanvas, { type MascotCanvasProps } from './MascotCanvas';
import PsdSampleMascot from './PsdSampleMascot';
import { matchesSampleOutfit } from '../Renderer/PsdSample/sampleAssets';
import type { SampleState } from '../Renderer/PsdSample/types';

export default function MascotSurface(props: MascotCanvasProps & { skinPath: string; state: SampleState }) {
  const [fallback, setFallback] = useState<string | null>(null);
  const handleFallback = useCallback((reason: string) => {
    console.warn('[PSD sample] degraded; using original Canvas renderer:', reason);
    setFallback(reason);
  }, []);
  if (matchesSampleOutfit(props.skinPath) && !fallback) return <PsdSampleMascot {...props} onFallback={handleFallback} />;
  return <div className="w-full h-full" data-mascot-renderer="canvas" data-support={fallback ? 'degraded' : 'supported'} title={fallback ?? undefined}>
    <MascotCanvas {...props} />
  </div>;
}
