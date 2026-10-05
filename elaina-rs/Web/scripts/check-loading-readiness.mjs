import { readFileSync, writeFileSync, mkdtempSync, existsSync, rmSync } from 'node:fs';
import { resolve, join, sep, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';
import { createServer } from 'node:http';
import { spawn } from 'node:child_process';
import { build } from 'vite';

// Production loading UI and bootstrap with a controllable native readiness boundary.
// This fixture does not claim real model inference or foreground native input.
const web = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const fixture = mkdtempSync(join(tmpdir(), 'elaina-loading-'));
const source = file => JSON.stringify(join(web, 'src', file).replaceAll('\\', '/'));
const browser = process.env.ELAINA_TEST_BROWSER || (process.platform === 'win32'
  ? join(process.env['ProgramFiles(x86)'], 'Microsoft/Edge/Application/msedge.exe') : 'chromium');
const assets = join(web, 'dist/assets');
const css = readFileSync(join(assets, readFileSync(join(web,'dist/index.html'),'utf8').match(/<link[^>]+href="\/assets\/([^"/]+\.css)"/)[1]));
writeFileSync(join(fixture, 'index.html'), '<html><head><meta charset="utf-8"><link rel="stylesheet" href="/style.css"><style>*,*::before,*::after{animation:none!important;transition:none!important}</style></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>');
writeFileSync(join(fixture, 'entry.tsx'), `
import React from 'react';
import{createRoot}from'react-dom/client';
import LoadingScreen from ${source('UI/LoadingScreen.tsx')};
import{commandBus}from ${source('Service/commandBus.ts')};
import HeaderBadges from ${source('UI/HeaderBadges.tsx')};
import UserSpeechBubble from ${source('UI/UserSpeechBubble.tsx')};
import{useShellPanelsBinding}from ${source('Service/useShellPanelsBinding.ts')};
import{useRuntimeBootstrap}from ${source('Service/useRuntimeBootstrap.ts')};
import{useToolbarRenderSync}from ${source('Renderer/useToolbarRenderSync.ts')};
import{HitRegionRegistry}from ${source('Renderer/HitRegionRegistry.ts')};
window.requestAnimationFrame=callback=>window.setTimeout(()=>callback(performance.now()),16);window.cancelAnimationFrame=id=>window.clearTimeout(id);
const noop=()=>{};let id=0,mode='prod',minimizes=0,maximizes=0,quits=0,drags=0,completions=0,statusPolls=0,welcomes=0;
const probes=[],updates=[],errors=[],unexpected=[];let current;
window.addEventListener('error',e=>errors.push(e.message));window.addEventListener('unhandledrejection',e=>errors.push(String(e.reason)));
const sprite='data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><rect width="80" height="80" fill="purple"/></svg>');
window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:noop};
window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'main'},currentWebview:{label:'main'}},transformCallback:()=>++id,unregisterCallback:noop,convertFileSrc:()=>sprite,
 invoke:async(name,args)=>{
  if(name==='plugin:event|listen')return ++id;
  if(name==='plugin:event|unlisten')return;
  if(name==='plugin:window|is_maximized')return false;
  if(name==='plugin:window|minimize'){minimizes++;return;}
  if(name==='plugin:window|toggle_maximize'){maximizes++;return;}
  if(name==='plugin:window|start_dragging'){drags++;return;}
  if(name==='dispatch_app_command'){
   const command=args.command,p=command.payload;let payload;
   switch(command.kind){
    case'window_launch_mode_read':payload=mode;break;
    case'window_quit':quits++;payload={};break;
    case'settings_read':
     if(p.scope==='status')payload={intimacy:10,mood:'Normal',level_description:'fixture'};
     else if(p.scope==='life_state')payload={offline_travel_bridge:null};
     else if(p.scope==='runtime_config')payload={tts_primary:{provider:'Style-Bert-VITS2-JPEXTRA',model:'fixture'},companion:{tts_speech_language:'ja'},stardust:{}};
     else throw Error('Unexpected settings scope '+p.scope);break;
    case'render_resource_read':payload='fixture-avatar';break;
    case'speech_service_status':statusPolls++;payload=[{service:'style-bert-vits2-jpextra',label:'Fixture TTS',online:true,model_status:'unknown'}];break;
    case'speech_synthesize':payload=p.cache_only?{cached:[{index:0,wav_path:'fixture-cached-opening.wav'}]}:{wav_path:'fixture-cached-opening.wav'};break;
    case'speech_service_start':
     if(p.service!=='style-bert-vits2-jpextra'||p.model!=='fixture'||p.verify_ready!==true)throw Error('Readiness route/flag not bound');
     return await new Promise((resolve,reject)=>probes.push({resolve:()=>resolve({ok:true,payload:{}}),reject}));
    case'window_click_through_update':updates.push(p);payload={};break;
    default:throw Error('Unexpected protocol command '+command.kind);
   }
   return{ok:true,payload};
  }
  unexpected.push(name);throw Error('Unexpected fixture IPC: '+name);
 }};
const pause=ms=>new Promise(r=>setTimeout(r,ms));
const wait=async(fn)=>{for(let i=0;i<250;i++){if(fn())return;await pause(20);}throw Error('condition timeout');};
const assert=(value,message)=>{if(!value)throw Error(message);};
const overlay=()=>document.querySelector('[data-loading-window-controls]');
const skip=()=>document.querySelector('[data-skip-engine-loading]');
const background=()=>document.querySelector('[data-native-interactive="background_engine_loading"]');
const badge=()=>document.querySelector('[data-engine-preparation]');
const stage=()=>current.loadingSteps.find(s=>s.id==='tts');
const reachable=element=>{assert(element,'Missing control');const r=element.getBoundingClientRect();assert(r.left>=0&&r.right<=innerWidth&&r.top>=0&&r.bottom<=innerHeight,'Control outside viewport');const hit=document.elementFromPoint(r.left+r.width/2,r.top+r.height/2);assert(element===hit||element.contains(hit),'Control is covered');};
const fits=()=>{
 const content=document.querySelector('[data-loading-content]');
 const avatar=document.querySelector('.loading-avatar');reachable(avatar);assert(getComputedStyle(avatar).display!=='none'&&avatar.getBoundingClientRect().height>=32,'Startup avatar hidden');
 const avatarImage=avatar.querySelector('img');assert(avatarImage?.complete&&avatarImage.naturalWidth>0,'Startup avatar image failed');
 assert(content.scrollHeight<=content.clientHeight+1,'Loading content needs scrolling');
 assert(getComputedStyle(content).overflowY!=='auto','Loading page has a scrollable entry panel');
 for(const el of [skip(),document.querySelector('[role="progressbar"]'),document.querySelector('.loading-progress [role="status"]')])reachable(el);
 assert(document.querySelectorAll('[data-skip-engine-loading]').length===1&&skip().textContent.includes('✨'),'Star is not the single quick entry');
 skip().focus();assert(document.activeElement===skip()&&skip().tagName==='BUTTON','Star cannot receive keyboard focus');
};

function Fixture(){
 const boot=useRuntimeBootstrap({setCharacterState:noop,setLevelDesc:noop,setMascotMood:noop,setRuntimeConfig:noop,setStatusText:noop,setTtsServices:noop,showSystemNotice:noop});current=boot;
 useToolbarRenderSync(boot.loadingVisible);
 const panels=useShellPanelsBinding({...boot,onQuit:()=>commandBus.quitApp(),closePlatform:noop,showPlatform:false,windowReady:true,showWelcomeBubble:opening=>{assert(opening===boot.startupOpening,'Welcome must use the selected cached opening');welcomes++;},onLoadingComplete:()=>completions++});
 return <><div data-main-ready={!boot.loadingVisible}>Companion</div><LoadingScreen model={panels.loading.model} actions={panels.loading.actions}/>{!boot.loadingVisible&&<><HeaderBadges isVisible intimacy={10} statusText="ready" micActive={false} buildMark="fixture" isLayoutEditable={false} onToggleLayoutEditable={noop} onResetLayout={noop} preparationSteps={boot.loadingSteps}/><div data-user-bubble><UserSpeechBubble bubbleVisible bubbleText="好吧，晚上好啊"/></div></>}</>;

}
(async()=>{
 let root=createRoot(document.getElementById('root'));root.render(<Fixture/>);
 await wait(()=>probes.length===1&&overlay());await pause(100);
 assert(innerWidth>=480&&innerHeight>=360,'Fixture smaller than supported minimum');
 // The maximize button's label follows the window state, so it is found by its state attribute.
 for(const selector of ['button[aria-label="最小化窗口"]','button[data-window-maximized]','button[aria-label="退出应用"]']){
  const button=document.querySelector(selector);reachable(button);button.dispatchEvent(new MouseEvent('mousedown',{button:0,bubbles:true,cancelable:true}));button.click();
  // Window operations are serialized; let each settle as separate user clicks would.
  await pause(30);
 }
 await pause(30);assert(minimizes===1&&maximizes===1&&quits===1&&drags===0,'Loading window controls dispatched incorrectly');reachable(skip());fits();
 const actualWidth=innerWidth;Object.defineProperty(window,'innerWidth',{configurable:true,value:1920});window.dispatchEvent(new Event('resize'));await pause(30);
 assert(updates.at(-1).hit_regions[0].bounds.width===1920,'Loading input stays trapped at pre-maximize size');Object.defineProperty(window,'innerWidth',{configurable:true,value:actualWidth});window.dispatchEvent(new Event('resize'));
 await pause(2200);fits();assert(stage().status==='loading'&&overlay()&&completions===0,'TCP online falsely finished engine readiness');
 assert(document.querySelector('[role="progressbar"]').getAttribute('aria-valuenow')==='4','Core/persona should be ready before optional voice');
 skip().click();skip().click();await pause(550);
 assert(!overlay()&&!background()&&badge()&&welcomes===0&&completions===1&&!current.loadingVisible,'Production skip did not enter exactly once');
 assert(stage().status==='loading'&&probes.length===1,'Skip restarted or cancelled background loading');
 assert(badge().textContent.includes('4/5'),'Existing badge must show pending progress');
 await pause(3200);assert(!background()&&badge()&&welcomes===1&&stage().status==='loading'&&completions===1&&statusPolls>=4,'Pending voice must stay visible without blocking the text opening');
 assert(!HitRegionRegistry.getAll().some(r=>r.id==='background_engine_loading'),'Independent preparation hit target remains');
 assert(!updates.at(-1).hit_regions.some(r=>r.id==='full_screen_overlay'),'Skip retained fullscreen click capture');
 probes[0].resolve();await wait(()=>stage().status==='done');await pause(100);
 assert(!badge()&&!background(),'Completed preparation must restore the ordinary badge');await pause(1000);
 assert(welcomes===1&&completions===1,'Successful readiness must play the opening exactly once');
 const user=document.querySelector('[data-user-bubble] p'),bg=getComputedStyle(user.parentElement).backgroundColor,fg=getComputedStyle(user).color;
 const rgb=value=>value.match(/[\\d.]+/g).map(Number),back=rgb(bg),front=rgb(fg),alpha=back[3]??1;
 const luminance=values=>values.slice(0,3).map(v=>{v/=255;return v<=.04045?v/12.92:((v+.055)/1.055)**2.4;}).reduce((sum,v,i)=>sum+v*[.2126,.7152,.0722][i],0);
 const surface=back.slice(0,3).map(v=>v*alpha+255*(1-alpha));
 assert((luminance(front)+.05)/(luminance(surface)+.05)>=7,'User text loses contrast over a white desktop: '+fg+' on '+bg);
 root.unmount();await pause(100);
 assert(HitRegionRegistry.getAll().length===0,'Success unmount leaked hit targets');
 mode='dev';root=createRoot(document.getElementById('root'));root.render(<Fixture/>);await wait(()=>probes.length===2&&current.launchMode==='dev');await pause(100);reachable(skip());fits();
 for(const button of overlay().querySelectorAll('button'))reachable(button);
 skip().click();await pause(550);assert(badge()&&!background()&&welcomes===1&&completions===2,'Development skip missing');probes[1].reject(Error('fixture model inference failed'));await wait(()=>stage().status==='error');await pause(4200);
 assert(badge()?.title.includes('fixture model inference failed'),'Readiness failure lost its diagnostic');assert(badge().textContent.includes('准备失败'),'Failure presented as complete');
 assert(completions===2&&welcomes===2&&!background(),'Failed voice must preserve one text opening and the existing diagnostic');root.unmount();await pause(100);
 mode='prod';root=createRoot(document.getElementById('root'));root.render(<Fixture/>);await wait(()=>probes.length===3);root.unmount();const pollsAtUnmount=statusPolls;probes[2].resolve();await pause(1200);
 assert(statusPolls===pollsAtUnmount&&completions===2&&HitRegionRegistry.getAll().length===0,'Unmount did not cancel polling/late completion');assert(!unexpected.length&&!errors.length,'Unexpected IPC/runtime errors: '+JSON.stringify({unexpected,errors}));
 mode='dev';root=createRoot(document.getElementById('root'));root.render(<Fixture/>);await wait(()=>probes.length===4);await wait(()=>!current.loadingVisible&&welcomes===3);
 assert(stage().status==='loading'&&badge()&&completions===3,'Automatic entry must not wait for the cold voice engine');probes[3].resolve();await wait(()=>stage().status==='done');await pause(500);assert(welcomes===3,'Background voice completion replayed the opening');root.unmount();await pause(100);
 const evidence={passed:true,minimizes,maximizes,quits,completions,welcomes,statusPolls,checks:['viewport fits without scroll or clipped progress','one central star button with keyboard focus','minimum-size loading window controls and skip reachability','loading native hit area follows maximize/resize','production and development skip enter exactly once','port-online stays pending until real readiness response','preparation uses existing badge after skip','opening text appears during voice startup and exactly once','failed voice keeps diagnostic and text opening','automatic entry does not await voice startup','user text contrast exceeds 7:1 on white desktop','native click-through restored after skip','unmount polling/timer/region cleanup'],limits:['Native APIs and model response mocked; real uncached synthesis policy covered separately by Rust tests']};
 document.body.innerHTML='<pre id="evidence"></pre>';document.getElementById('evidence').textContent=JSON.stringify(evidence);
})().catch(error=>{const pre=document.createElement('pre');pre.id='evidence';pre.textContent=JSON.stringify({passed:false,error:String(error),stack:error.stack,mode,minimizes,maximizes,quits,completions,statusPolls,steps:current?.loadingSteps,unexpected,errors,viewport:{width:innerWidth,height:innerHeight},dom:document.getElementById('root')?.innerHTML.slice(-1500)});document.body.append(pre);});
`);
let server;
const profile = mkdtempSync(join(tmpdir(), 'elaina-loading-browser-'));
try {
  const out = join(fixture, 'dist');
  await build({ root: fixture, configFile: join(web, 'vite.config.ts'), logLevel: 'warn', build: { outDir: out, emptyOutDir: true, rollupOptions: { input: { index: join(fixture, 'index.html') } } } });
  server = createServer((req, res) => {
    const url = new URL(req.url, 'http://localhost');
    if (url.pathname === '/style.css') { res.setHeader('Content-Type', 'text/css'); return res.end(css); }
    const file = resolve(out, '.' + (url.pathname === '/' ? '/index.html' : url.pathname));
    if (!file.startsWith(out + sep) || !existsSync(file)) { res.writeHead(404); return res.end(); }
    res.setHeader('Content-Type', file.endsWith('.js') ? 'application/javascript' : file.endsWith('.css') ? 'text/css' : 'text/html');
    res.end(readFileSync(file));
  });
  await new Promise(r => server.listen(0, '127.0.0.1', r));
  let output = '', errors = '';
  await new Promise((done, fail) => {
    const child = spawn(browser, ['--headless=new', '--disable-gpu', '--no-first-run', '--disable-background-networking', '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1', '--user-data-dir=' + profile, '--virtual-time-budget=30000', '--window-size='+(process.env.ELAINA_TEST_WINDOW_SIZE||'520,520'), '--dump-dom', `http://127.0.0.1:${server.address().port}/`], { windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] });
    child.stdout.on('data', b => output += b); child.stderr.on('data', b => errors += b); child.on('error', fail);
    const timer = setTimeout(() => { child.kill(); fail(Error('browser timeout')); }, 45000);
    child.on('close', code => { clearTimeout(timer); code === 0 ? done() : fail(Error('browser exit ' + code)); });
  });
  const match = output.match(/<pre id="evidence">([^<]+)<\/pre>/);
  if (!match) throw Error('No browser evidence: ' + errors.slice(-1200));
  const result = JSON.parse(match[1].replaceAll('&amp;', '&').replaceAll('&quot;', '"').replaceAll('&gt;', '>').replaceAll('&lt;', '<'));
  console.log(JSON.stringify(result, null, 2));
  if (!result.passed) throw Error(result.error);
} finally {
  if (server) await new Promise(r => server.close(r));
  for (const path of [fixture, profile]) try { rmSync(path, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 }); } catch {}
}
