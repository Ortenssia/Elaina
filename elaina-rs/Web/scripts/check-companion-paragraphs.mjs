import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import { launchTestBrowser } from './lib/playwright-browser.mjs';

const web = join(dirname(fileURLToPath(import.meta.url)), '..');
const source = file => JSON.stringify(join(web, 'src', file).replaceAll('\\', '/'));
const nativeOutput = process.argv[2] === '--native-fixture' ? process.argv[3] : null;
const fixture = mkdtempSync(join(tmpdir(), 'elaina-paragraphs-'));
let browser;
try {
  await build({
    plugins: [{name:'fixture-event-transport',setup(builder) {
      builder.onResolve({filter:/^\.\/eventBus$/}, args => args.importer.replaceAll('\\','/').endsWith('/useCompanionEventBridge.ts') ? {path:'transport',namespace:'paragraph-fixture'} : undefined);
      builder.onLoad({filter:/.*/,namespace:'paragraph-fixture'}, () => ({contents:'export const wireCompanionEventBus = async handlers => { window.fixtureBus = handlers; return () => { window.fixtureBus = null; }; };',loader:'js'}));
    }}],
    stdin: {resolveDir:web,loader:'tsx',contents:`
      import React,{useState} from 'react';
      import {createRoot} from 'react-dom/client';
      import SpeechBubble from ${source('UI/SpeechBubble.tsx')};
      import {useCompanionDialogueStream} from ${source('Service/useCompanionDialogueStream.ts')};
      import {useCompanionEventBridge} from ${source('Service/useCompanionEventBridge.ts')};
      import {splitVoiceSyncSegments} from ${source('Service/voiceSyncReveal.ts')};
      const nativeInvoke = window.__TAURI_INTERNALS__?.invoke.bind(window.__TAURI_INTERNALS__);
      window.__TAURI_INTERNALS__ = {...window.__TAURI_INTERNALS__,invoke:async()=>({ok:true,payload:{}})};
      const noop = ()=>{};
      const errors=[];window.addEventListener('error',event=>errors.push(event.message));
      window.addEventListener('unhandledrejection',event=>errors.push(String(event.reason)));
      let serial=0;
      const event=(name,payload={},status='delta')=>({id:'paragraph-event-'+ ++serial,source:'engine.dialogue',kind:status==='started'?'capability_started':'output_delta',status,correlation_id:'paragraph-turn',payload:{domain:'dialogue',surface_mode:'companion',session_id:'default',event:name,...payload}});
      function Fixture() {
        const [text,setBubbleText]=useState(''),[subtitle,setBubbleSubtitleText]=useState(''),[visible,setBubbleVisible]=useState(false);
        const [view,setView]=useState({primary:'zh',subtitle:false,subtitleLanguage:'ja',speechLanguage:'ja',style:'natural',mode:'instant',voice:false});
        const bubbles={setBubbleText,setBubbleSubtitleText,setBubbleVisible,setBubbleActionText:noop,resetBubble:()=>{setBubbleText('');setBubbleSubtitleText('');setBubbleVisible(false);},scheduleBubbleHide:noop,clearBubbleTimer:noop,showUserBubble:noop};
        const stream=useCompanionDialogueStream({bubbles,interactionLanguage:'zh',setSubmissionLocked:noop,setStatusText:noop,ttsSpeechLanguage:view.speechLanguage,voiceEnabled:view.voice,responseDisplayMode:view.mode,displayPrimaryLanguage:view.primary,displaySubtitleEnabled:view.subtitle,displaySubtitleLanguage:view.subtitleLanguage,emotionDecorationStyle:view.style});
        useCompanionEventBridge({sessionId:'default',dialogueStream:stream,bubbles,
          audio:{claimExpectedSpeech:()=>null,currentPlaybackIntent:()=>1,isPlaybackIntentCurrent:()=>true,stopAudio:()=>1,transitionSpeechPlayback:noop,playWav:noop},
          finishDialogueTurn:noop,scheduleDialogueIdleFinish:noop,setCharacterState:noop,setCurrentMood:noop,setSubmissionLocked:noop,setMascotMood:noop,setMascotMotionGroup:noop,setMediaBusy:noop,setStatusText:noop,showSystemNotice:noop,statusText:'ready',reserveSubmissionLock:()=>true,releaseSubmissionLock:noop,voiceEnabled:view.voice});
        window.fixture={view,setView,stream};
        return <SpeechBubble bubbleVisible={visible} bubbleText={text} subtitleText={subtitle}/>;
      }
      const host=document.createElement('div');host.id='paragraph-fixture';document.body.append(host);
      const root=createRoot(host);root.render(<Fixture/>);
      const wait=async(predicate,label)=>{for(let i=0;i<200;i++){if(predicate())return;await new Promise(resolve=>setTimeout(resolve,10));}throw Error('timeout: '+label);};
      const text=()=>host.querySelector('p')?.textContent||'';
      const subtitle=()=>host.querySelectorAll('p')[1]?.textContent||'';
      const checkLayout=(expected,index=0)=>{
        const paragraph=host.querySelectorAll('p')[index];
        if(getComputedStyle(paragraph).whiteSpace!=='pre-wrap')throw Error('production whitespace style missing');
        const offset=expected.indexOf('\\n');
        if(offset>=0 && expected.slice(offset+1).trim()) {
          const node=paragraph.firstChild,range=document.createRange();
          range.setStart(node,0);range.setEnd(node,1);const first=range.getBoundingClientRect().top;
          const next=offset+1+expected.slice(offset+1).search(/\\S/);
          range.setStart(node,next);range.setEnd(node,next+1);
          if(range.getBoundingClientRect().top<=first)throw Error('paragraph rendered on same line');
        }
      };
      window.fixtureRunChecks=async()=>{
        await wait(()=>!!window.fixtureBus&&!!window.fixture,'mount');
        const samples=['第一句。\\n\\n第二句！','\\n开头。 \\n\\n 后续？','one sentence!\\r\\n\\r\\nnext sentence.','第一行\\n第二行'];
        for(const sample of samples)if(splitVoiceSyncSegments(sample).join('')!==sample)throw Error('voice-sync segmentation flattened whitespace');
        const scenarios=[
          {primary:'zh',subtitle:true,subtitleLanguage:'ja',speechLanguage:'ja',style:'natural',mode:'instant',voice:false},
          {primary:'ja',subtitle:true,subtitleLanguage:'zh',speechLanguage:'ja',style:'natural',mode:'instant',voice:false},
          {primary:'en',subtitle:true,subtitleLanguage:'zh',speechLanguage:'en',style:'natural',mode:'instant',voice:false},
          {primary:'zh',subtitle:false,subtitleLanguage:'ja',speechLanguage:'ja',style:'restrained',mode:'instant',voice:false},
          {primary:'zh',subtitle:true,subtitleLanguage:'ja',speechLanguage:'ja',style:'natural',mode:'voice_sync',voice:true},
          {primary:'ja',subtitle:true,subtitleLanguage:'zh',speechLanguage:'ja',style:'natural',mode:'voice_sync',voice:true},
          {primary:'ja',subtitle:true,subtitleLanguage:'zh',speechLanguage:'zh',style:'natural',mode:'instant',voice:false},
          {primary:'ja',subtitle:true,subtitleLanguage:'zh',speechLanguage:'ja',style:'natural',mode:'instant',voice:false,emptySpeech:true},
        ];
        for(const view of scenarios) {
          window.fixture.setView(view);await wait(()=>window.fixture.view===view||JSON.stringify(window.fixture.view)===JSON.stringify(view),'options');
          await new Promise(resolve=>setTimeout(resolve,20));
          window.fixtureBus.onObjectEvent(event('',{},'started'));
          window.fixtureBus.onObjectEvent(event('zh_token',{text:'思考中...'}));
          const display=view.style==='restrained'?['第一段。\\n\\n补充一句。','第二段。']:['第一段 😊\\n\\n补充一句。','第二段 (≧▽≦)'];
          const speech=view.speechLanguage==='en'?['First paragraph.','Next paragraph.']:view.speechLanguage==='zh'?['第一段。','第二段。']:['最初です。','次です。'];
          if(view.emptySpeech)speech[1]='';
          for(let index=0;index<2;index++)window.fixtureBus.onObjectEvent(event('companion_beat',{beat:{schemaId:'elaina.companion-beat.v1',sessionId:'default',turnId:'paragraph-turn',sequence:index+1,spokenZh:display[index],speech:speech[index],speechLanguage:view.speechLanguage,emotion:'Happy',motion:'none',pauseAfterMs:0,finalBeat:index===1}}));
          const spoken=speech.filter(Boolean);
          const zh=display.join('\\n'),ja=view.speechLanguage==='ja'?spoken.join('\\n'):'',en=view.speechLanguage==='en'?spoken.join('\\n'):'';
          const primary=view.primary==='ja'?ja:view.primary==='en'?en:zh;
          const secondary=view.subtitle?(view.subtitleLanguage==='ja'?ja:zh):'';
          if(view.mode==='voice_sync') {
            window.fixture.stream.startReveal('paragraph-turn');
            await wait(()=>text()===splitVoiceSyncSegments(primary)[0],'streaming first reveal');
            window.fixture.stream.updateRevealPacing('paragraph-turn',1,1);
          }
          await wait(()=>text()===primary&&subtitle()===secondary,'streamed paragraphs before final snapshot');
          window.fixtureBus.onSemanticEvent({event_type:'reply_parsed',payload:{correlation_id:'paragraph-turn',reply:{display_zh:zh,display_ja:ja,display_en:en}}});
          const result=window.fixture.stream.finish(view.voice);
          if(result.speech!==spoken.join(' '))throw Error('display separator entered canonical speech');
          if(view.mode==='voice_sync') {
            window.fixture.stream.startReveal('paragraph-turn');
            const first=splitVoiceSyncSegments(primary)[0];
            await wait(()=>text()===first,'first reveal');
            if(!primary.startsWith(text())||!secondary.startsWith(subtitle()))throw Error('reveal changed paragraph prefix');
            window.fixture.stream.updateRevealPacing('paragraph-turn',1,1);
          }
          await wait(()=>text()===primary&&subtitle()===secondary,'paragraphs and subtitles');
          if(primary)checkLayout(primary);
          if(secondary)checkLayout(secondary,1);
          window.fixture.stream.revealFullText();
          await wait(()=>text()===primary&&subtitle()===secondary,'completion preserved paragraphs');
        }
        // Legacy transport chunks are not new paragraphs.
        window.fixture.setView(scenarios[0]);await wait(()=>window.fixture.view.mode==='instant','legacy options');await new Promise(resolve=>setTimeout(resolve,20));
        window.fixtureBus.onObjectEvent(event('zh_token',{text:'思考中...'}));
        window.fixtureBus.onObjectEvent(event('zh_token',{text:'第一句'}));
        window.fixtureBus.onObjectEvent(event('zh_token',{text:'，继续。'}));
        await wait(()=>text()==='第一句，继续。','legacy chunks');

        // A turn owns its display/voice choices even if settings change mid-turn.
        window.fixture.setView(scenarios[0]);
        await wait(()=>window.fixture.view===scenarios[0],'snapshot initial options');
        await new Promise(resolve=>setTimeout(resolve,20));
        window.fixture.stream.beginStream('Happy','snapshot-turn');
        window.fixture.stream.replaceText('回合中文','回合日本語','Turn English');
        await wait(()=>text()==='回合中文'&&subtitle()==='回合日本語','initial turn display');
        const nextView={...scenarios[0],primary:'en',subtitleLanguage:'zh',speechLanguage:'en'};
        window.fixture.setView(nextView);
        await wait(()=>window.fixture.view===nextView,'changed options');
        await new Promise(resolve=>setTimeout(resolve,20));
        window.fixture.stream.appendZh('追加');
        window.fixture.stream.appendJa('追加');
        window.fixture.stream.appendEn(' appended');
        await wait(()=>text()==='回合中文追加'&&subtitle()==='回合日本語追加','captured streaming choices');
        if(window.fixture.stream.finish(false).speech!=='回合日本語追加')throw Error('current turn adopted new speech language');
        window.fixture.stream.revealFullText();
        await wait(()=>text()==='回合中文追加'&&subtitle()==='回合日本語追加','captured completion choices');
        window.fixture.stream.beginStream('Happy','next-snapshot-turn');
        window.fixture.stream.replaceText('新回合中文','新回合日本語','Next turn English');
        await wait(()=>text()==='Next turn English'&&subtitle()==='新回合中文','next turn display choices');
        if(window.fixture.stream.finish(false).speech!=='Next turn English')throw Error('next turn missed new speech language');
        if(errors.length)throw Error(errors.join('; '));
        root.unmount();return {passed:true,scenarios:9,splitterCases:4,snapshotChecks:2,checks:['production event bridge and hook','multiple beats and internal blank lines','primary and subtitle paragraphs','progressive voice-sync and final snapshot','canonical speech unchanged','empty speech does not invent paragraphs','pre-wrap style and real line geometry','legacy chunks remain contiguous','current and next turn preserve display/voice option snapshots'],limits:['synthetic transport; no external model or audible playback']};
      };
      ${nativeOutput ? "window.fixtureRunChecks().then(payload=>nativeInvoke('plugin:event|emit',{event:'layout-smoke-result',payload})).catch(error=>nativeInvoke('plugin:event|emit',{event:'layout-smoke-result',payload:{passed:false,error:String(error)}}));" : ''}
    `},
    bundle:true,format:'iife',jsx:'automatic',tsconfigRaw:{},outfile:nativeOutput||join(fixture,'app.js'),define:{'process.env.NODE_ENV':'"development"'},
  });
  if(nativeOutput)console.log(JSON.stringify({nativeFixture:nativeOutput}));
  else {
    browser=await launchTestBrowser();
    const page=await browser.newPage();await page.route('**/*',route=>route.abort());
    const errors=[];page.on('pageerror',error=>errors.push(String(error)));
    await page.setContent('<html><meta charset="utf-8"><body></body></html>');
    const assets=join(web,'dist','assets');
    for(const css of readdirSync(assets).filter(file=>file.endsWith('.css')))await page.evaluate(content=>{
      const style=document.createElement('style');style.textContent=content;document.head.append(style);
    },readFileSync(join(assets,css),'utf8'));
    await page.addScriptTag({content:readFileSync(join(fixture,'app.js'),'utf8')});
    const result=await page.evaluate(()=>window.fixtureRunChecks());
    assert.equal(result.passed,true);assert.equal(result.scenarios,9);assert.deepEqual(errors,[]);
    console.log(JSON.stringify(result));
  }
} finally {await browser?.close();rmSync(fixture,{recursive:true,force:true});}
