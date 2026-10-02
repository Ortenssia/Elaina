import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const web = join(dirname(fileURLToPath(import.meta.url)), '..');
const source = file => JSON.stringify(join(web, 'src', file).replaceAll('\\', '/'));
const nativeOutput = process.argv[2] === '--native-fixture' ? process.argv[3] : null;
const fixture = mkdtempSync(join(tmpdir(), 'elaina-decoration-ui-'));
let browser;
try {
  await build({
    stdin: { resolveDir: web, loader: 'tsx', contents: `
      import React, {useState} from 'react';
      import {createRoot} from 'react-dom/client';
      import SpeechBubble from ${source('UI/SpeechBubble.tsx')};
      import {useCompanionDialogueStream} from ${source('Service/useCompanionDialogueStream.ts')};
      import {parseCompanionBeatEvent} from ${source('Service/companionBeatEvents.ts')};
      const nativeInvoke = window.__TAURI_INTERNALS__?.invoke.bind(window.__TAURI_INTERNALS__);
      window.__TAURI_INTERNALS__ = {...window.__TAURI_INTERNALS__, invoke: async () => ({ok:true,payload:{}})};
      const errors = [];
      window.addEventListener('error', event => errors.push(event.message));
      window.addEventListener('unhandledrejection', event => errors.push(String(event.reason)));
      function Fixture() {
        const [text,setBubbleText] = useState(''), [subtitle,setBubbleSubtitleText] = useState('');
        const [visible,setBubbleVisible] = useState(false), [style,setStyle] = useState('natural');
        const noop = () => {};
        const stream = useCompanionDialogueStream({
          bubbles: {setBubbleText,setBubbleSubtitleText,setBubbleVisible,setBubbleActionText:noop,resetBubble:noop,scheduleBubbleHide:noop},
          interactionLanguage:'zh',setSubmissionLocked:noop,setStatusText:noop,ttsSpeechLanguage:'ja',voiceEnabled:false,responseDisplayMode:'instant',
          displayPrimaryLanguage:'zh',displaySubtitleEnabled:false,displaySubtitleLanguage:'ja',emotionDecorationStyle:style
        });
        window.fixture = {style, setStyle, push(spokenZh) {
          const parsed = parseCompanionBeatEvent({source:'engine.dialogue',kind:'output_delta',status:'delta',correlation_id:'turn-decoration',payload:{
            domain:'dialogue',event:'companion_beat',surface_mode:'companion',session_id:'default',beat:{
              schemaId:'elaina.companion-beat.v1',sessionId:'default',turnId:'turn-decoration',sequence:1,spokenZh,speech:'お帰りなさい。',
              speechLanguage:'ja',emotion:'Happy',motion:'none',pauseAfterMs:0,finalBeat:true
            }
          }});
          if (!parsed) throw Error('decorated beat rejected');
          stream.beginStream('Happy','turn-decoration');
          stream.appendZh(parsed.beat.spokenZh); stream.appendJa(parsed.beat.speech);
          window.fixtureSpeech = stream.finish(false).speech;
        }};
        return <SpeechBubble bubbleVisible={visible} bubbleText={text} subtitleText={subtitle}/>;
      }
      const host = document.createElement('div'); host.id = 'emotion-fixture'; document.body.append(host);
      const root = createRoot(host); root.render(<Fixture/>);
      const wait = async (predicate, label) => {
        for (let i=0;i<100;i++) {if (predicate()) return; await new Promise(resolve=>setTimeout(resolve,10));}
        throw Error('timeout: '+label);
      };
      window.fixtureRunChecks = async () => {
        await wait(()=>!!window.fixture,'mount');
        for (const style of ['natural','lively','restrained']) {
          window.fixture.setStyle(style); await wait(()=>window.fixture.style===style,'style');
          for (const decoration of ['😊','❤️','👩🏽‍💻','🇯🇵','1️⃣','(≧▽≦)','ヽ(・∀・)ﾉ','QAQ']) {
            // Restrained events arrive already cleaned by the production parser.
            const text = style==='restrained' ? '欢迎回来' : '欢迎回来 '+decoration;
            window.fixture.push(text); await wait(()=>host.querySelector('p')?.textContent===text,'bubble '+decoration);
            if (window.fixtureSpeech!=='お帰りなさい。') throw Error('speech changed');
          }
        }
        if (errors.length) throw Error(errors.join('; '));
        const result = {passed:true,cases:24,checks:['strict beat parsing','production dialogue hook and SpeechBubble','complete Emoji/kaomoji display','restrained parser-cleaned text','plain Japanese speech'],limits:['fixture inputs; font appearance and audio perception are unverified']};
        root.unmount(); return result;
      };
      ${nativeOutput ? "window.fixtureRunChecks().then(payload=>nativeInvoke('plugin:event|emit',{event:'layout-smoke-result',payload})).catch(error=>nativeInvoke('plugin:event|emit',{event:'layout-smoke-result',payload:{passed:false,error:String(error)}}));" : ''}
    `},
    bundle: true, format: 'iife', jsx: 'automatic', tsconfigRaw: {},
    outfile: nativeOutput || join(fixture, 'app.js'), define: {'process.env.NODE_ENV':'"development"'},
  });
  if (nativeOutput) {
    console.log(JSON.stringify({nativeFixture: nativeOutput}));
  } else {
    const { chromium } = createRequire(import.meta.url)('playwright');
    browser = await chromium.launch({headless:true,...(process.env.ELAINA_TEST_BROWSER ? {executablePath:process.env.ELAINA_TEST_BROWSER} : process.platform==='win32' ? {channel:'msedge'} : {})});
    const page = await browser.newPage();
    const errors = []; page.on('pageerror', error => errors.push(String(error)));
    await page.setContent('<html><meta charset="utf-8"><body></body></html>');
    await page.addScriptTag({content:readFileSync(join(fixture,'app.js'),'utf8')});
    const result = await page.evaluate(()=>window.fixtureRunChecks());
    assert.equal(result.cases,24); assert.equal(result.passed,true); assert.deepEqual(errors,[]);
    console.log(JSON.stringify(result));
  }
} finally {
  await browser?.close();
  rmSync(fixture,{recursive:true,force:true});
}
