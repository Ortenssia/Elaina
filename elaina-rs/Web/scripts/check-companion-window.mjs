import { readFileSync, readdirSync, writeFileSync, mkdtempSync, existsSync, rmSync } from 'node:fs';
import { resolve, join, sep, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';
import { createServer } from 'node:http';
import { spawn } from 'node:child_process';
import { build } from 'vite';

// Production React components and hooks, isolated storage and an explicit IPC boundary.
// Pointer capture is simulated for synthetic events; native OS motion is not claimed.
const web = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const fixture = mkdtempSync(join(tmpdir(), 'elaina-window-'));
const source = file => JSON.stringify(join(web, 'src', file).replaceAll('\\', '/'));
const browser = process.env.ELAINA_TEST_BROWSER || (process.platform === 'win32'
  ? join(process.env['ProgramFiles(x86)'], 'Microsoft/Edge/Application/msedge.exe') : 'chromium');
const assets = join(web, 'dist/assets');
const css = readFileSync(join(assets, readdirSync(assets).find(name => name.endsWith('.css'))));
writeFileSync(join(fixture, 'index.html'), '<html><head><meta charset="utf-8"><link rel="stylesheet" href="/style.css"></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>');
writeFileSync(join(fixture, 'entry.tsx'), `
import React,{useRef,useState} from 'react';
import{createRoot}from'react-dom/client';
import CompanionStage from ${source('UI/CompanionStage.tsx')};
import{HitRegionRegistry}from ${source('Renderer/HitRegionRegistry.ts')};
import{useToolbarRenderSync}from ${source('Renderer/useToolbarRenderSync.ts')};
window.requestAnimationFrame=callback=>window.setTimeout(()=>callback(performance.now()),16);window.cancelAnimationFrame=id=>window.clearTimeout(id);
const noop=()=>{};let id=0,drags=0,clicks=0,maximized=false,updates=[],sizes=[],resizes=[],unexpected=[];
let change,top,remount;const errors=[];const warn=console.warn;console.warn=(...args)=>{errors.push(args.map(String).join(' '));warn(...args);};window.addEventListener('error',e=>errors.push(e.message));window.addEventListener('unhandledrejection',e=>errors.push(String(e.reason)));
const sprite='data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="330" height="500"><rect width="330" height="500" fill="purple"/></svg>');
window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:noop};
window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'main'},currentWebview:{label:'main'}},
 transformCallback:()=>++id,unregisterCallback:noop,convertFileSrc:()=>sprite,
 invoke:async(name,args)=>{
  if(name==='plugin:event|listen')return ++id;
  if(name==='plugin:event|unlisten'||name==='plugin:window|set_always_on_top')return;
  if(name==='plugin:window|current_monitor'||name==='plugin:window|primary_monitor')return {name:'fixture',scaleFactor:2,size:{width:3840,height:2160},position:{x:0,y:0},workArea:{position:{x:0,y:0},size:{width:3840,height:2080}}};
  if(name==='plugin:window|is_maximized')return maximized;
  if(name==='plugin:window|set_size'){sizes.push(JSON.parse(JSON.stringify(args.value)).Logical);return;}
  if(name==='plugin:window|start_dragging'){drags++;return;}
  if(name==='plugin:window|start_resize_dragging'){resizes.push(args.value);return;}
  if(name==='plugin:webview|get_all_webviews'||name==='plugin:window|get_all_windows')return [];
  if(name==='dispatch_app_command'){
   const command=args.command;
   if(command.kind==='render_resource_read')return{ok:true,payload:{canvas_width:330,canvas_height:500,cache_dir:'fixture',layers:[{name:'body',filename:'body.svg',x:0,y:0,width:330,height:500,depth:0.5,z_index:0}]}};
   if(command.kind==='settings_read'&&command.payload.scope==='hit_zones')return{ok:true,payload:[]};
   if(command.kind==='window_click_through_update'){updates.push(command.payload);return{ok:true,payload:{}};}
  }
  unexpected.push(name);throw Error('Unexpected fixture IPC: '+name);
 }};
const captures=new WeakMap();
HTMLElement.prototype.setPointerCapture=function(id){captures.set(this,id);};
HTMLElement.prototype.hasPointerCapture=function(id){return captures.get(this)===id;};
HTMLElement.prototype.releasePointerCapture=function(){captures.delete(this);};
const pause=ms=>new Promise(r=>setTimeout(r,ms));
const wait=async(fn)=>{for(let i=0;i<250;i++){if(fn())return;await pause(20);}throw Error('condition timeout');};
const assert=(value,message)=>{if(!value)throw Error(message);};
const surface=()=>document.querySelector('[data-native-interactive="companion_window"]');
const mascot=()=>document.querySelector('[data-native-interactive="draggable_wrapper_mascot"]');
const slider=()=>document.getElementById('mascot-size');
const mouse=(target,button=0)=>target.dispatchEvent(new MouseEvent('mousedown',{bubbles:true,cancelable:true,button}));
const pointer=(target,type,x=200,y=200,id=1)=>target.dispatchEvent(new PointerEvent(type,{bubbles:true,cancelable:true,button:0,buttons:type==='pointerup'?0:1,pointerId:id,screenX:x,screenY:y,clientX:x,clientY:y}));
const range=async value=>{Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(slider(),String(value));slider().dispatchEvent(new Event('input',{bubbles:true}));await pause(40);};
const saved=()=>JSON.parse(localStorage.getItem('elaina_layout_offsets')??'{}');
(async()=>{
 const{useWindowShell}=await import(${source('Service/useWindowShell.ts')});
 const{CLOSED_MOUTH_SIGNAL}=await import(${source('Service/mouthSignal.ts')});
 localStorage.setItem('elaina_window_size',JSON.stringify({width:1111,height:777}));
 localStorage.setItem('elaina_layout_offsets',JSON.stringify({mascot:{x:-100,y:-20,scale:0.8}}));
 function Fixture(){
  const[override,setOverride]=useState({});change=setOverride;
  const[alwaysOnTop,setTop]=useState(true);top=setTop;
  const[key,setKey]=useState(0);remount=()=>setKey(k=>k+1);
  const shell=useWindowShell({alwaysOnTop});useToolbarRenderSync(false);
  const refs={cameraPreviewRef:useRef(null),cameraVideoRef:useRef(null),chatPanelRef:useRef(null),controlBarRef:useRef(null),headerBadgesRef:useRef(null)};
  const model={hasActiveAudio:false,buildMark:'fixture',bubbleActionText:'',bubbleText:'',bubbleSubtitleText:'',bubbleVisible:false,cameraOpen:false,currentSkinPath:'fixture',skinRenderRevision:0,submissionLocked:false,inputText:'',intimacy:10,isControlsVisible:true,keyboardOpen:false,mascotMood:'Normal',mascotRenderScale:2,mascotOnlyCapture:false,companionCaptureSuppressed:false,mediaBusy:false,micActive:false,motionGroup:'Idle',mouthSignal:CLOSED_MOUTH_SIGNAL,showSettings:false,statusText:'ready',systemNotice:'',userBubbleText:'',userBubbleVisible:false,voiceEnabled:false,ttsServices:[],activeCapabilityBubbles:new Map(),...override};
  const actions=new Proxy({onStartWindowDrag:shell.startWindowDrag,onMascotPartClick:()=>clicks++},{get:(target,key)=>target[key]??noop});
  return <CompanionStage key={key} refs={refs} model={model} actions={actions}/>;
 }
 const root=createRoot(document.getElementById('root'));root.render(<React.StrictMode><Fixture/></React.StrictMode>);
 await wait(()=>slider()&&document.querySelector('canvas')&&sizes.length);await pause(600);
 assert(slider().value==='80','legacy mascot scale not restored');
 assert(sizes.at(-1).width===1111&&sizes.at(-1).height===777,'free logical window size not restored');
 assert(HitRegionRegistry.getAll().some(r=>r.id==='companion_window'&&r.bounds.width>=window.innerWidth-2),'blank viewport is not native interactive');
 assert(updates.some(u=>u.object_id==='renderer.toolbar'&&u.hit_regions.some(r=>r.id==='companion_window')),'native hit regions not dispatched');
 mouse(surface());assert(drags===1,'blank-space window drag missing');mouse(surface(),2);assert(drags===1,'right mouse started drag');
 for(const element of document.querySelectorAll('button,input'))mouse(element);
 assert(drags===1,'controls accidentally started window drag');
 for(const direction of ['North','South','East','West','NorthEast','NorthWest','SouthEast','SouthWest'])mouse(document.querySelector('[data-window-resize="'+direction+'"]'));
 assert(resizes.length===8&&new Set(resizes).size===8&&drags===1,'resize edge routing failed');
 await wait(()=>updates.some(u=>u.object_id==='renderer.mascot'&&u.hit_regions.length>0));
 const canvas=document.querySelector('canvas');const rect=canvas.getBoundingClientRect();
 const x=rect.left+rect.width/2,y=rect.top+rect.height/2;
 pointer(canvas,'pointerdown',x,y);mouse(canvas);pointer(canvas,'pointerup',x,y);
 assert(clicks===1&&drags===1,'ordinary mascot click was swallowed by drag');
 pointer(canvas,'pointerdown',x,y);pointer(canvas,'pointermove',x+25,y+20);pointer(canvas,'pointermove',x+35,y+30);pointer(canvas,'pointerup',x+35,y+30);
 assert(drags===2&&clicks===1,'mascot drag repeated or triggered click');
 pointer(canvas,'pointerdown',x,y);pointer(canvas,'pointercancel',x,y);pointer(canvas,'pointerup',x,y);
 assert(clicks===1,'cancelled pointer clicked mascot');
 pointer(canvas,'pointerdown',x,y);pointer(canvas,'lostpointercapture',x,y);pointer(canvas,'pointerup',x,y);
 assert(clicks===1,'lost capture clicked mascot');
 await range(123);assert(Math.abs(mascot().getBoundingClientRect().width-330*1.23)<1,'continuous scale not rendered');
 assert(saved().mascot.scale===1.23,'scale did not persist');
 const wheel=new WheelEvent('wheel',{deltaY:-80,bubbles:true,cancelable:true});canvas.dispatchEvent(wheel);await pause(40);
 assert(wheel.defaultPrevented&&saved().mascot.scale>1.23,'locked wheel zoom failed');
 await range(25);canvas.dispatchEvent(new WheelEvent('wheel',{deltaY:120,bubbles:true,cancelable:true}));await pause(30);assert(saved().mascot.scale===0.25,'minimum zoom failed');
 await range(300);canvas.dispatchEvent(new WheelEvent('wheel',{deltaY:-120,bubbles:true,cancelable:true}));await pause(30);assert(saved().mascot.scale===3,'maximum zoom failed');
 await range(110);const scaleBefore=saved().mascot.scale;remount();await pause(100);assert(Number(slider().value)===110&&saved().mascot.scale===scaleBefore,'remount lost scale');
 document.querySelector('button[title="恢复看板娘默认大小"]').click();await pause(50);assert(Number(slider().value)===100,'reset size failed');
 change({keyboardOpen:true});await pause(100);mouse(document.getElementById('companion-chat-input'));assert(drags===2,'chat input drags window');
 const chat=document.querySelector('[data-native-interactive="draggable_wrapper_chatPanel"]').getBoundingClientRect();
 assert(slider().getBoundingClientRect().bottom<=chat.top,'size slider covers chat input');
 document.querySelector('button[title^="微调UI布局"]').click();await pause(80);
 const edit=mascot().querySelector('[data-no-drag]');
 pointer(edit,'pointerdown',200,200);pointer(edit,'pointermove',180,160);pointer(edit,'pointerup',180,160);
 assert(drags===2&&Math.abs(saved().mascot.x)>0,'layout editing moved native window');
 pointer(edit,'pointerdown',200,200);pointer(edit,'pointercancel',200,200);const position=saved().mascot.x;pointer(edit,'pointermove',300,300);assert(saved().mascot.x===position,'cancelled layout drag continued');
 Array.from(document.querySelectorAll('button')).find(b=>b.textContent.includes('保存并锁定布局')).click();await pause(40);
 const initialSizes=sizes.length;top(false);await pause(60);assert(sizes.length===initialSizes,'always-on-top reset free size');
 Object.defineProperty(window,'innerWidth',{configurable:true,value:520});Object.defineProperty(window,'innerHeight',{configurable:true,value:400});
 window.dispatchEvent(new Event('resize'));await pause(350);
 assert(JSON.parse(localStorage.getItem('elaina_window_size')).width===520,'resized dimensions not saved');
 const smallBar=document.querySelector('[data-native-interactive="draggable_wrapper_controlBar"]').getBoundingClientRect();assert(slider().getBoundingClientRect().bottom<smallBar.top,'size control overlaps small-window buttons');
 for(const id of ['badges','controlBar','chatPanel']){
  const r=document.querySelector('[data-native-interactive="draggable_wrapper_'+id+'"]').getBoundingClientRect();assert(r.left>=0&&r.right<=522&&r.top>=0&&r.bottom<=402,'widget stranded after resize: '+id);
 }
 maximized=true;Object.defineProperty(window,'innerWidth',{configurable:true,value:1920});window.dispatchEvent(new Event('resize'));await pause(350);
 assert(JSON.parse(localStorage.getItem('elaina_window_size')).width===520,'maximized size replaced restore size');maximized=false;
 change({mascotOnlyCapture:true});await pause(70);assert(!slider()&&!document.querySelector('[data-window-resize]')&&!HitRegionRegistry.getAll().some(r=>r.id==='companion_window'),'capture leaked chrome/blank hit region');
 change({companionCaptureSuppressed:true});await pause(70);assert(!surface()&&!HitRegionRegistry.getAll().some(r=>r.id==='companion_window'),'suppressed capture retained interactive surface');
 change({});localStorage.setItem('elaina_layout_offsets',JSON.stringify({mascot:{x:99999,y:-99999,scale:1.1}}));remount();await pause(100);assert(Number(slider().value)===110,'offscreen layout lost saved scale');
 localStorage.setItem('elaina_layout_offsets','null');remount();await pause(100);assert(Number(slider().value)===100,'malformed layout broke stage');
 root.unmount();await pause(100);assert(HitRegionRegistry.getAll().length===0,'unmount leaked native regions');
 localStorage.setItem('elaina_window_size',JSON.stringify({width:999999,height:999999}));const next=createRoot(document.getElementById('root'));next.render(<Fixture/>);await wait(()=>sizes.at(-1).width===1920);assert(sizes.at(-1).height===1040,'monitor DPI/work area clamp failed');next.unmount();
 assert(unexpected.length===0,'unexpected IPC: '+unexpected.join(','));
 const evidence={passed:true,drags,clicks,resizeDirections:resizes,checks:['full viewport native hit regions','blank and mascot native drag routing','click and drag separation','pointer cancellation','button/input exclusions','all eight resize edges','continuous 25-300% slider and locked wheel zoom','persistence/reset/malformed storage','reachable resized layout','layout drag isolation','maximized-size exclusion','logical DPI restore clamp','capture and StrictMode cleanup'],limits:['IPC mocked; no claim of foreground OS pointer ergonomics']};
 document.body.innerHTML='<pre id="evidence"></pre>';document.getElementById('evidence').textContent=JSON.stringify(evidence);
})().catch(error=>{const pre=document.createElement('pre');pre.id='evidence';pre.textContent=JSON.stringify({passed:false,error:String(error),stack:error.stack,drags,clicks,sizes,resizes,unexpected,errors,dom:document.getElementById('root')?.innerHTML.slice(0,800)});document.body.append(pre);});
`);
let server;
const profile = mkdtempSync(join(tmpdir(), 'elaina-window-browser-'));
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
    const child = spawn(browser, ['--headless=new', '--disable-gpu', '--no-first-run', '--disable-background-networking', '--user-data-dir=' + profile, '--virtual-time-budget=18000', '--window-size=1100,850', '--dump-dom', `http://127.0.0.1:${server.address().port}/`], { windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] });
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
