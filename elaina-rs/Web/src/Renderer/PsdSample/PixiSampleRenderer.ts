import { Application, Container, Graphics, MeshPlane, Sprite, Texture, type BLEND_MODES } from 'pixi.js';
import type { PartRole, Rect, SampleLayer, SampleManifest, SampleRenderer } from './types';

interface Part {
  layer: SampleLayer; role: PartRole; node: Container; sprite: MeshPlane;
  rest: Float32Array; mask?: Graphics; closed?: Sprite;
}
const isHead = (role: PartRole) => !['fixed', 'body', 'neck'].includes(role);

/** Owns its textures, GPU context and transforms; no global Pixi Assets cache. */
export async function createSampleRenderer(
  canvas: HTMLCanvasElement,
  manifest: SampleManifest,
  baseUrl: string,
  signal: AbortSignal,
  resolution = 2,
): Promise<SampleRenderer> {
  const app = new Application();
  const textures = new Map<string, Texture>();
  const alphaMaps = new Map<string, ImageData>();
  const bitmaps: ImageBitmap[] = [];
  let disposed = false;
  const destroy = () => {
    if (disposed) return;
    disposed = true;
    if (app.renderer) app.destroy(false, { children: true, texture: false });
    textures.forEach(texture => texture.destroy(true));
    bitmaps.forEach(bitmap => bitmap.close());
  };
  try {
    if (signal.aborted) throw new DOMException('Aborted', 'AbortError');
    await app.init({ canvas, preference: 'webgl', autoStart: false, sharedTicker: false,
      backgroundAlpha: 0, antialias: true, resolution: Math.min(3, Math.max(1, resolution)),
      width: Math.max(canvas.clientWidth, 1), height: Math.max(canvas.clientHeight, 1) });
    const filenames = [...new Set([...manifest.layers.map(l => l.filename), ...Object.values(manifest.facial)])];
    // All settled prevents late image completions from escaping cleanup on failure.
    const loads = await Promise.allSettled(filenames.map(async name => {
      const response = await fetch(new URL(name, baseUrl), { signal });
      if (!response.ok) throw new Error(`Missing sample texture: ${name}`);
      const bitmap = await createImageBitmap(await response.blob());
      bitmaps.push(bitmap);
      const surface = document.createElement('canvas');
      surface.width = bitmap.width; surface.height = bitmap.height;
      const context = surface.getContext('2d')!;
      context.drawImage(bitmap, 0, 0);
      alphaMaps.set(name, context.getImageData(0, 0, bitmap.width, bitmap.height));
      textures.set(name, Texture.from(bitmap));
    }));
    const failed = loads.find((result): result is PromiseRejectedResult => result.status === 'rejected');
    if (failed) throw failed.reason;
    if (signal.aborted) throw new DOMException('Aborted', 'AbortError');
    const root = new Container();
    app.stage.addChild(root);
    const profile = manifest.profile;
    const parts: Part[] = [];
    const debug = new Graphics();
    const facial = (name: string) => textures.get(manifest.facial[name]);
    let mouthIndex = 0;
    const mouthTextures = [textures.get(manifest.layers.find(l => profile.bindings[l.name] === 'mouth')!.filename)!,
      facial('mouth-small'), facial('mouth-medium'), facial('mouth-open')];
    const mouthSprite = new Sprite(mouthTextures[0]);
    for (const layer of [...manifest.layers].sort((a, b) => a.z_index - b.z_index)) {
      const role = profile.bindings[layer.name];
      const node = new Container();
      const sprite = new MeshPlane({ texture: textures.get(layer.filename)!, verticesX: 5, verticesY: 7 });
      const mode = layer.blend_mode === 'normal' || !layer.blend_mode ? 'normal' : layer.blend_mode;
      sprite.blendMode = mode as BLEND_MODES;
      sprite.alpha = layer.opacity ?? 1;
      node.addChild(sprite);
      root.addChild(node);
      const part: Part = { layer, role, node, sprite, rest: new Float32Array(sprite.geometry.positions) };
      if (role.startsWith('eye') || role.startsWith('iris')) {
        part.mask = new Graphics();
        node.addChild(part.mask);
        sprite.mask = part.mask;
      }
      if (role.startsWith('lash')) {
        const texture = facial(role === 'lashLeft' ? 'eye-closed-left' : 'eye-closed-right');
        if (texture) { part.closed = new Sprite(texture); node.addChild(part.closed); }
      }
      if (role === 'mouth') node.addChild(mouthSprite);
      parts.push(part);
    }
    root.addChild(debug);
    const [headX, headY] = profile.headPivot;
    const positionRect = (sprite: Sprite, rect: Rect, px: number, py: number) => {
      sprite.position.set(rect[0] - px, rect[1] - py); sprite.width = rect[2]; sprite.height = rect[3];
    };
    let frame = 0;

    const draw: SampleRenderer['draw'] = (pose, showDebug = false, portrait = false) => {
      if (disposed) return;
      const width = Math.max(1, canvas.clientWidth);
      const height = Math.max(1, canvas.clientHeight);
      if (app.screen.width !== width || app.screen.height !== height) app.renderer.resize(width, height);
      const bounds: Rect = portrait ? [480, 0, 350, 390] : profile.bounds;
      const scale = Math.min(width * 0.94 / bounds[2], height * 0.94 / bounds[3]);
      root.scale.set(scale);
      root.position.set(width / 2 - (bounds[0] + bounds[2] / 2) * scale, height / 2 - (bounds[1] + bounds[3] / 2) * scale);
      // A little hysteresis prevents audio noise from rapidly changing mouth art.
      const levels = [0.075, 0.34, 0.66];
      while (mouthIndex < 3 && pose.mouth > levels[mouthIndex] + 0.035) mouthIndex++;
      while (mouthIndex > 0 && pose.mouth < levels[mouthIndex - 1] - 0.025) mouthIndex--;
      let closedEyes = 0;
      for (const part of parts) {
        const { layer, role, node, sprite, rest } = part;
        const head = isHead(role);
        const pivot = head ? profile.headPivot : profile.bodyPivot;
        const breath = role === 'fixed' ? 0 : pose.breath * (head ? -0.4 : -0.2);
        node.position.set(pivot[0] + (head ? pose.headX : 0), pivot[1] + breath + (head ? pose.headY : 0));
        node.rotation = head ? pose.headRoll : role === 'fixed' ? 0 : pose.bodyRoll;
        sprite.position.set(layer.x - pivot[0], layer.y - pivot[1]);
        sprite.alpha = layer.opacity ?? 1;
        sprite.visible = true;
        const positions = sprite.geometry.positions;
        positions.set(rest);
        if (role === 'hairBack' || role === 'hairFront') {
          // Roots stay attached. Deflection increases quadratically toward tips.
          for (let i = 0; i < positions.length; i += 2) {
            const weight = rest[i + 1] / layer.height;
            positions[i] += pose.hair * (role === 'hairFront' ? 0.32 : 1) * weight * weight;
          }
        } else if (role === 'body') {
          for (let i = 0; i < positions.length; i += 2) {
            const globalY = layer.y + rest[i + 1];
            positions[i + 1] -= pose.breath * Math.max(0, 1 - Math.abs(globalY - 280) / 330) * 0.7;
          }
        } else if (role === 'neck') {
          // Deform upper neck toward the head; lower neckline remains anchored.
          for (let i = 0; i < positions.length; i += 2) {
            const weight = 1 - rest[i + 1] / layer.height;
            const x = layer.x + rest[i] - headX;
            const y = layer.y + rest[i + 1] - headY;
            positions[i] += (x * Math.cos(pose.headRoll) - y * Math.sin(pose.headRoll) - x + pose.headX) * weight;
            positions[i + 1] += (x * Math.sin(pose.headRoll) + y * Math.cos(pose.headRoll) - y + pose.headY) * weight;
          }
        }
        if (role.startsWith('brow')) sprite.y += role === 'browLeft' ? pose.browLeft : pose.browRight;
        const left = role.endsWith('Left');
        if (role.startsWith('eye') || role.startsWith('iris') || role.startsWith('lash')) {
          const eye = profile.eyes[left ? 'left' : 'right'];
          const open = Math.min(1, left ? pose.eyeLeft : pose.eyeRight);
          const [x, y, w, h] = eye.bounds;
          const floor = y + h * 0.92;
          const top = floor - h * open;
          part.mask?.clear().rect(x - headX - 2, top - headY, w + 4, h * open + 1).fill(0xffffff);
          if (role.startsWith('iris')) {
            sprite.x += pose.gazeX * 1.65; sprite.y += pose.gazeY * 0.85;
          }
          if (role.startsWith('lash')) {
            // Move/deform the upper lid over the eye; never flatten the iris.
            for (let i = 0; i < positions.length; i += 2) {
              const weight = 1 - rest[i + 1] / layer.height;
              positions[i + 1] += (1 - open) * h * 0.54 * weight;
            }
            if (part.closed) {
              const closedWeight = Math.max(0, Math.min(1, (0.36 - open) / 0.22));
              sprite.alpha *= 1 - closedWeight;
              part.closed.alpha = closedWeight;
              if (closedWeight > 0.5) closedEyes++;
              positionRect(part.closed, eye.closedBounds, headX, headY);
            }
          }
        }
        if (role === 'mouth') {
          const smiling = mouthIndex === 0 && pose.smile > 0.5 && facial('mouth-smile');
          const texture = smiling || mouthTextures[mouthIndex];
          if (texture && (mouthIndex > 0 || smiling)) {
            sprite.visible = false; mouthSprite.visible = true; mouthSprite.texture = texture;
            const [x, y, w, h] = profile.mouthBounds;
            const factor = smiling ? 0.27 : mouthIndex === 1 ? 0.35 : mouthIndex === 2 ? 0.7 : 1;
            positionRect(mouthSprite, [x, y + h * (1 - factor) / 2, w, h * factor], headX, headY);
          } else {
            mouthSprite.visible = false;
            // If optional candidate artwork is unavailable, keep speech visible
            // through the same bounded authored-pixel deformation as Canvas.
            for (let i = 1; i < positions.length; i += 2) {
              positions[i] = layer.height / 2 + (rest[i] - layer.height / 2) * (1 + pose.mouth * 0.42);
            }
          }
          canvas.dataset.sampleMouth = mouthSprite.visible ? (smiling ? 'smile' : ['original', 'small', 'medium', 'open'][mouthIndex]) : 'original';
        }
        sprite.geometry.getBuffer('aPosition').update();
      }
      debug.clear();
      if (showDebug) {
        debug.circle(headX, headY, 4).stroke({ color: 0x83ffe2, width: 1.5 });
        for (const eye of Object.values(profile.eyes)) debug.rect(...eye.bounds).stroke({ color: 0x83ffe2, width: 0.8 });
        debug.rect(...profile.mouthBounds).stroke({ color: 0xffd48b, width: 0.8 });
        for (const part of parts.filter(p => p.role.startsWith('hair'))) {
          const positions = part.sprite.geometry.positions;
          for (let i = 0; i < positions.length; i += 2) {
            const point = root.toLocal(part.sprite.toGlobal({ x: positions[i], y: positions[i + 1] }));
            debug.circle(point.x, point.y, 1.3).fill(0x83ffe2);
          }
        }
      }
      app.render();
      canvas.dataset.sampleFrames = String(++frame);
      canvas.dataset.sampleClosedEyes = String(closedEyes);
    };
    const regions: SampleRenderer['regions'] = () => disposed ? [] : parts.filter(p => p.sprite.visible).map(part => {
      const box = part.sprite.getBounds();
      return { name: part.layer.name, x: box.x, y: box.y, width: box.width, height: box.height };
    });
    const hitTest: SampleRenderer['hitTest'] = (x, y) => {
      if (disposed) return null;
      for (const part of [...parts].reverse()) {
        const box = part.sprite.getBounds();
        if (x < box.x || y < box.y || x > box.x + box.width || y > box.y + box.height) continue;
        const local = part.sprite.toLocal({ x, y });
        const positions = part.sprite.geometry.positions;
        const uvs = part.sprite.geometry.uvs;
        const indices = part.sprite.geometry.indices;
        const alpha = alphaMaps.get(part.layer.filename)!;
        let opaque = false;
        for (let i = 0; i < indices.length; i += 3) {
          const a = indices[i] * 2, b = indices[i + 1] * 2, c = indices[i + 2] * 2;
          const determinant = (positions[b + 1] - positions[c + 1]) * (positions[a] - positions[c])
            + (positions[c] - positions[b]) * (positions[a + 1] - positions[c + 1]);
          if (Math.abs(determinant) < 1e-8) continue;
          const wa = ((positions[b + 1] - positions[c + 1]) * (local.x - positions[c])
            + (positions[c] - positions[b]) * (local.y - positions[c + 1])) / determinant;
          const wb = ((positions[c + 1] - positions[a + 1]) * (local.x - positions[c])
            + (positions[a] - positions[c]) * (local.y - positions[c + 1])) / determinant;
          const wc = 1 - wa - wb;
          if (wa < 0 || wb < 0 || wc < 0) continue;
          const px = Math.min(alpha.width - 1, Math.max(0, Math.floor((wa * uvs[a] + wb * uvs[b] + wc * uvs[c]) * alpha.width)));
          const py = Math.min(alpha.height - 1, Math.max(0, Math.floor((wa * uvs[a + 1] + wb * uvs[b + 1] + wc * uvs[c + 1]) * alpha.height)));
          opaque = alpha.data[(py * alpha.width + px) * 4 + 3] > 40;
          break;
        }
        if (!opaque) continue;
        if (isHead(part.role)) return 'head';
        return 'body';
      }
      return null;
    };
    return { draw, hitTest, regions, destroy };
  } catch (error) { destroy(); throw error; }
}
