import type { SampleManifest } from './types';

export const sampleBaseUrl = () => new URL('./mascot-sample/', document.baseURI).href;
export async function loadSampleManifest(signal?: AbortSignal): Promise<SampleManifest> {
  const response = await fetch(new URL('manifest.json', sampleBaseUrl()), { signal });
  if (!response.ok) throw new Error(`Sample manifest unavailable (${response.status})`);
  const data = await response.json();
  if (!data.available) throw new Error(data.reason || 'Local sample artwork is unavailable');
  if (data.profile?.version !== 1 || !Array.isArray(data.layers) || !data.layers.length) {
    throw new Error('Unsupported sample asset format');
  }
  return data as SampleManifest;
}
export function matchesSampleOutfit(path: string) {
  return /(?:^|\/)私服\/私服\.psd$/iu.test(path.replace(/\\/g, '/'));
}
