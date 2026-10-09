import { runDomFixture } from './lib/dom-fixture.mjs';
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { resolve, join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';

// Render the production controls; only the avatar lookup and draft owner are mocked.
const web = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const fixture = mkdtempSync(join(tmpdir(), 'elaina-appearance-'));
const source = file => JSON.stringify(join(web, 'src', file).replaceAll('\\', '/'));
const assets = join(web, 'dist/assets');
const css = readFileSync(join(assets, readFileSync(join(web, 'dist/index.html'), 'utf8').match(/<link[^>]+href="\/assets\/([^"/]+\.css)"/)[1]));
writeFileSync(join(fixture, 'index.html'), '<html><head><meta charset="utf-8"><link rel="stylesheet" href="/style.css"></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>');
writeFileSync(join(fixture, 'entry.tsx'), `
import React, { useState } from 'react';
import { createRoot } from 'react-dom/client';
import { SettingsTabAppearance } from ${source('UI/Settings/SettingsTabAppearance.tsx')};

const noop = () => {}, patches = [], errors = [];
window.addEventListener('error', event => errors.push(event.message));
window.addEventListener('unhandledrejection', event => errors.push(String(event.reason)));
window.__TAURI_INTERNALS__ = { invoke: async (name, args) => {
  if (name === 'dispatch_app_command' && args.command.kind === 'render_resource_read'
    && args.command.payload.resource === 'avatar_path') return { ok: true, payload: '' };
  throw Error('Unexpected fixture IPC: ' + name);
} };
const pause = () => new Promise(resolve => setTimeout(resolve, 35));
const assert = (value, message) => { if (!value) throw Error(message); };
let change;
function Fixture() {
  const [scenario, setScenario] = useState({ provider: 'style-bert-vits2-jpextra', status: 'idle', voice: null, callback: true });
  change = update => setScenario(previous => ({ ...previous, ...update }));
  return <SettingsTabAppearance skins={[]} currentSkinPath="fixture" selectedSkinPath="fixture"
    onSetSelectedSkinPath={noop} onSetSkin={noop} onRefreshSkinCache={async () => {}}
    characters={[]} activeCharacterId="fixture" onSwitchCharacter={noop}
    profileDraft={{ skin_prompt: '', description: '', voice: scenario.voice }}
    profileStatus={scenario.status} currentProvider={scenario.provider}
    onUpdateProfileVoiceDraft={scenario.callback ? patch => {
      patches.push(patch);
      setScenario(previous => ({ ...previous, voice: { ...previous.voice, ...patch } }));
    } : undefined} />;
}
const ranges = () => [...document.querySelectorAll('input[type="range"]')];
const labels = () => ranges().map(input => input.parentElement.querySelector('label').textContent);
const setRange = async (index, value) => {
  const input = ranges()[index];
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, String(value));
  input.dispatchEvent(new Event('input', { bubbles: true }));
  await pause();
};
// Independent expected behavior, including string attributes used by the native range.
const expected = [
  ['speed', '语速', '0.75', '1.25', '0.01', 1, 1.13],
  ['style_weight', '情绪风格强度', '0.0', '2.0', '0.05', 1.2, 0.35],
  ['rhythm_variation', '节奏灵动度', '0.0', '1.0', '0.05', 0.2, 0.7],
  ['voice_variation', '声线变化度', '0.1', '2.0', '0.05', 0.6, 1.15],
  ['pause_variation', '停顿变化度', '0.1', '2.0', '0.05', 0.8, 1.35],
];
(async () => {
  const root = createRoot(document.getElementById('root'));
  root.render(<React.StrictMode><Fixture /></React.StrictMode>);
  for (let attempt = 0; attempt < 100 && ranges().length !== 5; attempt++) await pause();
  assert(ranges().length === 5, 'Style-Bert must expose five voice sliders');
  document.querySelector('details').open = true;
  for (const [index, [key, label, min, max, step, fallback, edited]] of expected.entries()) {
    const input = ranges()[index];
    assert(input.min === min && input.max === max && input.step === step, key + ' bounds/step changed');
    assert(Number(input.value) === fallback && labels()[index] === label + '：' + fallback.toFixed(2), key + ' default changed');
    assert(!input.disabled && input.className === 'w-full accent-[var(--elaina-gold)]', key + ' enabled/style changed');
    await setRange(index, edited);
    assert(JSON.stringify(patches.at(-1)) === JSON.stringify({ [key]: edited }), key + ' patch changed');
    assert(labels()[index] === label + '：' + edited.toFixed(2), key + ' edited display changed');
  }
  for (const hint of ['调整句子节奏的起伏；较低更稳定，较高更活泼。', '调整每次生成时声音细节的变化程度。', '调整字词间隔和停顿的变化程度。']) {
    assert(document.body.textContent.includes(hint), 'Missing voice detail hint: ' + hint);
  }
  change({ voice: { speed: 1, style_weight: 0, rhythm_variation: 0, voice_variation: 0.1, pause_variation: 0.1 } });
  await pause();
  assert(labels()[1] === '情绪风格强度：0.00' && labels()[2] === '节奏灵动度：0.00', 'Zero values replaced by defaults');
  for (const provider of ['style-bert-vits2-jpextra', 'gpt-sovits-v2proplus', 'fixture-other']) {
    for (const status of ['idle', 'dirty', 'saved', 'error', 'loading', 'saving']) {
      change({ provider, status });
      await pause();
      assert(ranges().length === (provider === 'style-bert-vits2-jpextra' ? 5 : 2), provider + ' visibility changed');
      assert(ranges().every(input => input.disabled === ['loading', 'saving'].includes(status)), provider + '/' + status + ' disabled state changed');
      const isGpt = provider === 'gpt-sovits-v2proplus';
      assert(document.body.textContent.includes('（仅 Style-Bert）') === isGpt, provider + ' style annotation changed');
      assert(document.body.textContent.includes('当前 GPT-SoVITS 提供者不支持此参数') === isGpt, provider + ' unsupported hint changed');
    }
  }
  change({ provider: 'gpt-sovits-v2proplus', status: 'idle' });
  await pause();
  await setRange(1, 1.45);
  assert(JSON.stringify(patches.at(-1)) === '{"style_weight":1.45}', 'GPT style weight must remain editable');
  change({ callback: false });
  await pause();
  const before = patches.length;
  await setRange(0, 0.91);
  assert(patches.length === before, 'Absent callback must remain optional');
  root.unmount();
  await pause();
  assert(!errors.length, 'Unexpected runtime errors: ' + JSON.stringify(errors));
  const evidence = { passed: true, patches: patches.length,
    checks: ['five defaults, native ranges and exact patch keys', 'custom values, zero preservation and two decimal labels', 'all provider/status visibility and disabled states', 'editable GPT style weight and provider hints', 'optional callback'],
    limits: ['Mock draft owner and avatar lookup; persistence, audible output and physical desktop appearance are unverified'] };
  document.body.innerHTML = '<pre id="evidence"></pre>';
  document.getElementById('evidence').textContent = JSON.stringify(evidence);
})().catch(error => {
  const pre = document.createElement('pre'); pre.id = 'evidence';
  pre.textContent = JSON.stringify({ passed: false, error: String(error), stack: error.stack, errors });
  document.body.append(pre);
});
`);
const result = await runDomFixture(fixture, {
  stylesheet: { path: '/style.css', content: css },
  browserArgs: ['--virtual-time-budget=15000', '--window-size=1000,1100'],
});
console.log(JSON.stringify(result, null, 2));
if (!result.passed) throw Error(result.error);
