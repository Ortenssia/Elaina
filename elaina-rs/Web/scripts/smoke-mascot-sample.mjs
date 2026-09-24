import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { readFile, mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

const webRoot = fileURLToPath(new URL('../', import.meta.url));
const dist = path.join(webRoot, 'dist');
const evidence = path.resolve(webRoot, '../../diagnostics/psd-sample');
const manifest = JSON.parse(await readFile(path.join(dist, 'mascot-sample/manifest.json'), 'utf8'));
await mkdir(evidence, { recursive: true });
const mime = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.png': 'image/png', '.json': 'application/json', '.svg': 'image/svg+xml' };
const server = createServer(async (request, response) => {
  try {
    const pathname = decodeURIComponent(new URL(request.url, 'http://localhost').pathname);
    const file = path.resolve(dist, '.' + pathname);
    if (!file.startsWith(dist + path.sep)) { response.writeHead(403).end(); return; }
    const body = await readFile(file);
    response.writeHead(200, { 'content-type': mime[path.extname(file)] ?? 'application/octet-stream' });
    response.end(body);
  } catch { response.writeHead(404).end(); }
});
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
let browser;
const errors = [];
const traces = [];
try {
  browser = await chromium.launch({ headless: true,
    ...(process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE ? { executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE } : {}),
    args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
  const page = await browser.newPage({ viewport: { width: 1320, height: 1120 }, deviceScaleFactor: 1 });
  page.on('pageerror', error => errors.push(String(error)));
  const url = `http://127.0.0.1:${server.address().port}/mascot-preview.html`;
  await page.goto(url);
  await page.waitForFunction(() => window.__psdSampleTest?.inspect().support !== 'loading');
  const initial = await page.evaluate(() => window.__psdSampleTest.inspect());
  assert.equal(initial.support, 'supported', JSON.stringify(initial));
  await page.waitForFunction(() => window.__psdSampleTest.inspect().frames > 5);
  await page.getByRole('button', { name: '暂停', exact: true }).click();
  const start = await page.evaluate(() => window.__psdSampleTest.inspect());
  await page.waitForTimeout(200);
  const paused = await page.evaluate(() => window.__psdSampleTest.inspect());
  assert.equal(paused.time, start.time);
  await page.evaluate(() => { window.__psdSampleTest.action('wink'); window.__psdSampleTest.step(0.3); });
  const wink = await page.evaluate(() => window.__psdSampleTest.inspect());
  assert.ok(wink.pose.eyeLeft < 0.15 && wink.pose.eyeRight > 0.8, JSON.stringify(wink));
  if (manifest.artStatus === 'candidate') assert.equal(wink.closedEyeTextures, 1, 'Closed-eye artwork is actually drawn');
  traces.push({ scenario: 'wink', ...wink });
  await page.screenshot({ path: path.join(evidence, 'wink.png'), fullPage: true });
  await page.evaluate(() => { window.__psdSampleTest.step(1); window.__psdSampleTest.action('wink'); window.__psdSampleTest.step(0.3); });
  const replay = await page.evaluate(() => window.__psdSampleTest.inspect());
  assert.equal(replay.actionCount, wink.actionCount + 1);
  assert.ok(replay.pose.eyeLeft < 0.15);
  await page.evaluate(() => { window.__psdSampleTest.action('tilt_head'); window.__psdSampleTest.step(0.5); });
  const tilt = await page.evaluate(() => window.__psdSampleTest.inspect());
  assert.ok(tilt.pose.headRoll > 0.04);
  traces.push({ scenario: 'tilt', ...tilt });
  const regions = await page.evaluate(() => window.__psdSampleTest.regions());
  assert.ok(regions.length >= 20);
  assert.ok(regions.every(r => [r.x, r.y, r.width, r.height].every(Number.isFinite)));
  const face = regions.find(r => r.name === 'face');
  assert.equal(await page.evaluate(({ x, y }) => window.__psdSampleTest.hit(x, y), { x: face.x + face.width / 2, y: face.y + face.height / 2 }), 'head');
  await page.getByText('手动调节', { exact: true }).click();
  await page.getByRole('slider', { name: '开口参数' }).focus();
  await page.keyboard.press('End');
  await page.evaluate(() => window.__psdSampleTest.step(0.5));
  const speech = await page.evaluate(() => window.__psdSampleTest.inspect());
  assert.ok(speech.pose.mouth > 0.95);
  if (manifest.artStatus === 'candidate') assert.equal(speech.mouthTexture, 'open', 'Open-mouth texture is actually selected');
  traces.push({ scenario: 'open-mouth', ...speech });
  await page.screenshot({ path: path.join(evidence, 'speaking.png'), fullPage: true });
  await page.keyboard.press('Home');
  await page.evaluate(() => window.__psdSampleTest.step(1));
  assert.ok((await page.evaluate(() => window.__psdSampleTest.inspect())).pose.mouth < 0.001);
  await page.getByRole('button', { name: '查看全身', exact: true }).click();
  await page.getByRole('button', { name: '播放', exact: true }).click();
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(evidence, 'full-body.png'), fullPage: true });
  await page.reload();
  await page.waitForFunction(() => window.__psdSampleTest?.inspect().support === 'supported');
  // Explicitly exercise a lost GPU context; it must report degradation and stop.
  await page.evaluate(() => document.querySelector('canvas').dispatchEvent(new Event('webglcontextlost', { cancelable: true })));
  await page.waitForFunction(() => window.__psdSampleTest?.inspect().support === 'degraded');
  assert.equal(errors.length, 0, errors.join('\n'));
  await writeFile(path.join(evidence, 'browser-smoke.json'), JSON.stringify({ method: 'Headless Chromium WebGL via SwiftShader, built dist entry', visualAcceptance: 'not performed', traces, errors }, null, 2));
  console.log(`PSD browser smoke passed. Evidence: ${evidence}`);
} finally {
  await browser?.close();
  await new Promise(resolve => server.close(resolve));
}
