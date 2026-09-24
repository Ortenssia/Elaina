import { readFile, writeFile, mkdir, copyFile, stat } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const webRoot = fileURLToPath(new URL('../', import.meta.url));
const root = path.resolve(webRoot, '../..');
const profile = JSON.parse(await readFile(path.join(root, 'Tool/image/psd/profiles/casual-sample.json'), 'utf8'));
const output = path.join(webRoot, 'public/mascot-sample');
await mkdir(output, { recursive: true });
const manifestPath = path.join(output, 'manifest.json');
const source = path.join(root, profile.outfitPath);
const cache = path.join(source, profile.cacheName);
try {
  const layout = JSON.parse(await readFile(path.join(cache, 'model_layout.json'), 'utf8'));
  if (layout.model_name !== profile.modelName) throw new Error('Sample model name mismatch');
  const layers = layout.layers.filter(layer => layer.visible !== false);
  const names = new Set(layers.map(layer => layer.name));
  for (const name of Object.keys(profile.bindings)) {
    if (!names.has(name)) throw new Error(`Missing required sample part: ${name}`);
  }
  for (const layer of layers) {
    if (path.basename(layer.filename) !== layer.filename) throw new Error('Unsafe layer filename');
    if (![layer.x, layer.y, layer.width, layer.height, layer.z_index].every(Number.isFinite)
      || layer.width <= 0 || layer.height <= 0) throw new Error(`Invalid layer bounds: ${layer.name}`);
    if (!profile.bindings[layer.name]) throw new Error(`Unbound sample layer: ${layer.name}`);
    try { await copyFile(path.join(cache, layer.filename), path.join(output, layer.filename)); }
    catch (error) { throw new Error(`Incomplete PSD cache: ${layer.filename}`, { cause: error }); }
  }
  try { await copyFile(path.join(cache, 'src_img.png'), path.join(output, 'original.png')); }
  catch (error) { throw new Error('Incomplete PSD cache: original composite missing', { cause: error }); }
  const facial = {};
  for (const name of profile.faceSprites) {
    const file = `${name}.png`;
    try {
      await stat(path.join(source, 'animation-sample', file));
      await copyFile(path.join(source, 'animation-sample', file), path.join(output, file));
      facial[name] = file;
    } catch (error) {
      if (error.code !== 'ENOENT') throw error;
    }
  }
  const artComplete = profile.faceSprites.every(name => facial[name]);
  await writeFile(manifestPath, JSON.stringify({ available: true, profile, layers, facial,
    artStatus: artComplete ? 'candidate' : 'missing',
    artNotice: artComplete ? 'Reference-guided generated facial artwork; visual acceptance pending.' : 'Original facial textures retained; candidate artwork missing.' }, null, 2));
  console.log(`PSD sample packaged: ${layers.length} layers, ${Object.keys(facial).length} facial candidates.`);
} catch (error) {
  // User-provided character art is deliberately not distributed with the repo.
  // Only a genuinely absent cache is optional. A present, corrupt package fails.
  if (error.code !== 'ENOENT') throw error;
  await writeFile(manifestPath, JSON.stringify({ available: false, reason: 'Local casual PSD cache is missing. Generate its cache before packaging this sample.' }));
  console.log('PSD sample unavailable: local character assets missing; existing renderer remains available.');
}
