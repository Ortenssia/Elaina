import { runDomFixture } from './lib/dom-fixture.mjs';
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { resolve, join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';

// Production React components and hooks, isolated storage and an explicit IPC boundary.
// Pointer capture is simulated for synthetic events; native OS motion is not claimed.
const web = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const fixture = mkdtempSync(join(tmpdir(), 'elaina-window-'));
const source = file => JSON.stringify(join(web, 'src', file).replaceAll('\\', '/'));
const assets = join(web, 'dist/assets');
const css = readFileSync(join(assets, readFileSync(join(web,'dist/index.html'),'utf8').match(/<link[^>]+href="\/assets\/([^"/]+\.css)"/)[1]));
writeFileSync(join(fixture, 'index.html'), '<html><head><meta charset="utf-8"><link rel="stylesheet" href="/style.css"><style>*,*::before,*::after{animation:none!important;transition:none!important}</style></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>');
writeFileSync(join(fixture, 'entry.tsx'), `
import React,{useRef,useState} from 'react';
import{createRoot}from'react-dom/client';
import CompanionStage from ${source('UI/CompanionStage.tsx')};
import{HitRegionRegistry}from ${source('Renderer/HitRegionRegistry.ts')};
import{useToolbarRenderSync}from ${source('Renderer/useToolbarRenderSync.ts')};
import{rebaseDesktopScene}from ${source('Service/desktopLayout.ts')};
import{isCharacterPixel,alphaRuns}from ${source('components/MascotCanvas/AlphaHitTest.ts')};
window.requestAnimationFrame=callback=>window.setTimeout(()=>callback(performance.now()),16);window.cancelAnimationFrame=id=>window.clearTimeout(id);
const noop=()=>{};let id=0,drags=0,clicks=0,maximized=false,updates=[],sizes=[],positions=[],unexpected=[],change,remount,shellDesktop=false;
let native={x:200,y:100,width:1920,height:1200,scale:1},denyDesktop=false;
const errors=[];window.addEventListener('error',e=>errors.push(e.message));window.addEventListener('unhandledrejection',e=>errors.push(String(e.reason)));
// Transparent margins AND a transparent interior hole, unlike the old solid rectangle fixture.
const sprite='data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="330" height="500"><path fill="purple" fill-rule="evenodd" d="M70 60H260V440H70Z M140 210H190V290H140Z"/></svg>');
const resize=()=>{Object.defineProperty(window,'innerWidth',{configurable:true,value:native.width/native.scale});Object.defineProperty(window,'innerHeight',{configurable:true,value:native.height/native.scale});Object.defineProperty(window,'devicePixelRatio',{configurable:true,value:native.scale});window.dispatchEvent(new Event('resize'));};
resize();
window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:noop};
window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'main'},currentWebview:{label:'main'}},transformCallback:()=>++id,unregisterCallback:noop,convertFileSrc:()=>sprite,
 invoke:async(name,args)=>{
  if(name==='plugin:event|listen')return ++id;
  if(name==='plugin:event|unlisten'||name==='plugin:window|set_always_on_top')return;
  if(name==='plugin:window|outer_position')return {x:native.x,y:native.y};
  if(name==='plugin:window|inner_position')return {x:native.x,y:native.y};
  if(name==='plugin:window|inner_size')return {width:native.width,height:native.height};
  if(name==='plugin:window|scale_factor')return native.scale;
  if(name==='plugin:window|current_monitor')return native.x<0?{name:'left',scaleFactor:1.5,position:{x:-1920,y:-200},size:{width:1920,height:1280},workArea:{position:{x:-1920,y:-200},size:{width:1920,height:1240}}}:{name:'main',scaleFactor:1,position:{x:0,y:0},size:{width:1920,height:1200},workArea:{position:{x:0,y:0},size:{width:1920,height:1160}}};
  if(name==='plugin:window|primary_monitor')return {name:'main',scaleFactor:1,position:{x:0,y:0},size:{width:1920,height:1200},workArea:{position:{x:0,y:0},size:{width:1920,height:1160}}};
  if(name==='plugin:window|available_monitors')return [{name:'left',scaleFactor:1.5,position:{x:-1920,y:-200},size:{width:1920,height:1280},workArea:{position:{x:-1920,y:-200},size:{width:1920,height:1240}}},{name:'main',scaleFactor:1,position:{x:0,y:0},size:{width:1920,height:1200},workArea:{position:{x:0,y:0},size:{width:1920,height:1160}}}];
  if(name==='plugin:window|maximize'){if(denyDesktop)throw Error('denied');maximized=true;return;}
  if(name==='plugin:window|unmaximize'){maximized=false;return;}
  if(name==='plugin:window|is_maximized')return maximized;
  if(name==='migrate_companion_to_monitor'){
   const req=args.request||{};
   const mons=[{name:'left',x:-1920,y:-200,width:1920,height:1280,work_x:-1920,work_y:-200,work_width:1920,work_height:1240,scale_factor:1.5},{name:'main',x:0,y:0,width:1920,height:1200,work_x:0,work_y:0,work_width:1920,work_height:1160,scale_factor:1}];
   const target=req.cycle_next?(native.x<0?mons[1]:mons[0]):(req.screen_x!==undefined&&req.screen_x<0?mons[0]:req.monitor_name==='left'?mons[0]:mons[1]);
   const moved=native.x!==target.x||native.y!==target.y||native.width!==target.width||native.height!==target.height||!maximized;
   Object.assign(native,{x:target.x,y:target.y,width:target.width,height:target.height,scale:target.scale_factor});
   maximized=req.maximize!==false;resize();
   return{moved,monitor:target,monitor_count:mons.length};
  }
  if(name==='plugin:window|set_position'){const p=JSON.parse(JSON.stringify(args.value)).Physical;positions.push(p);native.x=p.x;native.y=p.y;return;}
  if(name==='plugin:window|set_size'){const size=JSON.parse(JSON.stringify(args.value));sizes.push(size);if(size.Physical){if(!denyDesktop){Object.assign(native,size.Physical);resize();}}return;}
  if(name==='plugin:window|start_dragging'){drags++;return;}
  if(name==='plugin:webview|get_all_webviews'||name==='plugin:window|get_all_windows')return [];
  if(name==='native_mascot_stage_sync')return{status:'unsupported',adapter_name:'',outfit_revision:0,mask_aspect:0.66,hit_rects:null,error:null};
  if(name==='native_mascot_stage_hide')return;
  if(name==='dispatch_app_command'){
   const command=args.command;
   if(command.kind==='render_resource_read')return{ok:true,payload:{canvas_width:330,canvas_height:500,cache_dir:'fixture',layers:[{name:'body',filename:'body.svg',x:0,y:0,width:330,height:500,depth:0.5,z_index:0}]}};
   if(command.kind==='settings_read'&&command.payload.scope==='hit_zones')return{ok:true,payload:[]};
   if(command.kind==='window_click_through_update'){updates.push(command.payload);return{ok:true,payload:{}};}
  }
  unexpected.push(name);throw Error('Unexpected fixture IPC: '+name);
 }};
const captures=new WeakMap();HTMLElement.prototype.setPointerCapture=function(id){captures.set(this,id);};HTMLElement.prototype.hasPointerCapture=function(id){return captures.get(this)===id;};HTMLElement.prototype.releasePointerCapture=function(){captures.delete(this);};
const pause=ms=>new Promise(r=>setTimeout(r,ms)),assert=(v,m)=>{if(!v)throw Error(m);};
const wait=async fn=>{for(let i=0;i<300;i++){if(fn())return;await pause(20);}throw Error('condition timeout');};
const pointer=(el,type,x,y,id=1)=>el.dispatchEvent(new PointerEvent(type,{bubbles:true,cancelable:true,button:0,buttons:type==='pointerup'?0:1,pointerId:id,screenX:x,screenY:y,clientX:x,clientY:y}));
const wheel=(el,x,y)=>{const e=new WheelEvent('wheel',{deltaY:-80,clientX:x,clientY:y,bubbles:true,cancelable:true});el.dispatchEvent(e);return e;};
const mascot=()=>document.querySelector('[data-native-interactive="draggable_wrapper_mascot"]'),surface=()=>document.querySelector('[data-native-interactive="companion_window"]');
const badges=()=>document.querySelector('[data-native-interactive="draggable_wrapper_badges"]');
const slider=()=>document.getElementById('mascot-size'),zoom=()=>Number(document.querySelector('[data-companion-zoom]')?.dataset.companionZoom);
const point=(fx=.3,fy=.4)=>{const c=document.querySelector('canvas'),r=c.getBoundingClientRect();return {c,x:r.left+r.width*fx,y:r.top+r.height*fy};};
const close=(a,b,m)=>assert(Math.abs(a-b)<1,m+': '+a+' != '+b);
const range=async n=>{Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(slider(),String(n));slider().dispatchEvent(new Event('input',{bubbles:true}));await pause(40);};
const layout=()=>document.querySelector('button[title^="微调UI布局"]');
const checkWrappers=(editable,capture=false)=>{
 const expected=capture?[['mascot','看板娘']]:[['badges','顶部徽章'],['bubble','魔女气泡'],['userBubble','用户气泡'],['mascot','看板娘'],['chatPanel','输入框'],['controlBar','控制栏']];
 const wrappers=[...document.querySelectorAll('[data-native-interactive^="draggable_wrapper_"]')];
 assert(wrappers.length===expected.length,'wrapper count changed');
 expected.forEach(([id,label],index)=>{
  const wrapper=wrappers[index],mascot=id==='mascot';
  assert(wrapper.dataset.nativeInteractive==='draggable_wrapper_'+id,'wrapper identity/order changed');
  assert(getComputedStyle(wrapper).zIndex===(mascot?'10':'50'),'wrapper layer changed: '+id);
  const overlay=wrapper.querySelector(':scope > .border-dashed');
  const expectsOverlay=editable&&!mascot&&id!=='controlBar';
  assert(!!overlay===expectsOverlay,'wrapper edit overlay changed: '+id);
  if(overlay)assert(overlay.textContent.includes(label),'wrapper edit label changed: '+id);
 });
};
(async()=>{
 const{useWindowShell}=await import(${source('Service/useWindowShell.ts')});
 const{CLOSED_MOUTH_SIGNAL}=await import(${source('Service/mouthSignal.ts')});
 localStorage.clear();localStorage.setItem('elaina_window_size',JSON.stringify({width:850,height:650}));
 function Fixture(){
  const[override,setOverride]=useState({});change=setOverride;const[key,setKey]=useState(0);remount=()=>setKey(k=>k+1);
  const shell=useWindowShell({});shellDesktop=shell.isDesktop;useToolbarRenderSync(false);
  const refs={cameraPreviewRef:useRef(null),cameraVideoRef:useRef(null),chatPanelRef:useRef(null),controlBarRef:useRef(null),headerBadgesRef:useRef(null)};
  const model={isDesktop:shell.isDesktop,hasActiveAudio:false,buildMark:'fixture',bubbleActionText:'',bubbleText:'测试布局',bubbleSubtitleText:'',bubbleVisible:true,cameraOpen:false,currentSkinPath:'fixture',skinRenderRevision:0,submissionLocked:false,inputText:'',intimacy:10,isControlsVisible:true,keyboardOpen:false,mascotMood:'Normal',mascotRenderScale:2,mascotOnlyCapture:false,companionCaptureSuppressed:false,mediaBusy:false,micActive:false,motionGroup:'Idle',mouthSignal:CLOSED_MOUTH_SIGNAL,showSettings:false,statusText:'ready',systemNotice:'',userBubbleText:'',userBubbleVisible:false,voiceEnabled:false,ttsServices:[],activeCapabilityBubbles:new Map(),...override};
  const actions=new Proxy({onStartWindowDrag:shell.startWindowDrag,onMascotPartClick:()=>clicks++},{get:(t,k)=>t[k]??noop});
  return shell.isWindowReady?<CompanionStage key={key} refs={refs} model={model} actions={actions}/>:null;
 }
 const root=createRoot(document.getElementById('root'));root.render(<React.StrictMode><Fixture/></React.StrictMode>);
 await wait(()=>document.querySelector('canvas'));await pause(800);
 assert(shellDesktop&&!slider(),'initial window/layout state wrong');
 checkWrappers(false);
 close(badges().getBoundingClientRect().top,15,'new layout lost initial top placement');
 const opaque=point(),blank=point(.05,.5),hole=point(.5,.5);
 assert(isCharacterPixel(opaque.c,opaque.x,opaque.y),'opaque fixture not painted');
 for(const p of [blank,hole]){
  assert(!isCharacterPixel(p.c,p.x,p.y),'transparent fixture not transparent');
  pointer(p.c,'pointerdown',p.x,p.y);pointer(p.c,'pointermove',p.x+60,p.y+30);pointer(p.c,'pointerup',p.x+60,p.y+30);
 }
 assert(clicks===0&&drags===0&&!localStorage.getItem('elaina_companion_position')?.includes('60'),'transparent gesture activated');
 assert(!HitRegionRegistry.getAll().some(r=>['companion_window','draggable_wrapper_mascot'].includes(r.id)),'bounding box hit region leaked');
 const regions=updates.filter(u=>u.object_id==='renderer.mascot').at(-1).hit_regions;
 const contains=p=>regions.some(r=>p.x>=r.bounds.x&&p.x<r.bounds.x+r.bounds.width&&p.y>=r.bounds.y&&p.y<r.bounds.y+r.bounds.height);
 assert(contains(opaque)&&!contains(blank)&&!contains(hole),'native hit regions bridge transparency');
 pointer(opaque.c,'pointerdown',opaque.x,opaque.y);pointer(opaque.c,'pointerup',opaque.x,opaque.y);assert(clicks===1,'opaque character click missing');
 for(const p of [opaque,blank,hole])assert(!wheel(p.c,p.x,p.y).defaultPrevented,'normal mode consumed wheel');
 wheel(surface(),20,20);await pause(60);assert(zoom()===1&&!slider(),'normal mode zoom changed');
 const before=mascot().getBoundingClientRect();pointer(opaque.c,'pointerdown',opaque.x,opaque.y);pointer(opaque.c,'pointermove',opaque.x-50,opaque.y-30);pointer(opaque.c,'pointerup',opaque.x-50,opaque.y-30);await pause(60);
 close(mascot().getBoundingClientRect().left,before.left-50,'opaque drag did not move scene');assert(clicks===1&&drags===0,'desktop drag became click/native drag');
 const beforeExpand=mascot().getBoundingClientRect(),badgesBeforeExpand=badges().getBoundingClientRect(),oldOrigin={x:native.x,y:native.y};
 layout().click();await wait(()=>slider());await pause(350);
 checkWrappers(true);
 // Single-monitor native-DPI architecture: layout mode stays on the current native-DPI
 // monitor without stretching one WebView across mixed-DPI displays.
 assert(native.width===1920&&native.height===1200&&native.scale===1,'layout mode must remain on native-DPI single monitor');
 close(mascot().getBoundingClientRect().left+native.x,beforeExpand.left+oldOrigin.x,'layout entry moved screen x');close(mascot().getBoundingClientRect().top+native.y,beforeExpand.top+oldOrigin.y,'layout entry moved screen y');
 close(badges().getBoundingClientRect().left+native.x,badgesBeforeExpand.left+oldOrigin.x,'layout entry moved status bar screen x');close(badges().getBoundingClientRect().top+native.y,badgesBeforeExpand.top+oldOrigin.y,'layout entry moved status bar screen y');
 assert(JSON.parse(localStorage.getItem('elaina_window_size')).width===850,'layout entry overwrote normal restore size');
 assert(!HitRegionRegistry.getAll().some(r=>['companion_window','draggable_wrapper_mascot'].includes(r.id)),'layout captured transparent desktop');
 const p=point(),b=point(.05,.5),h=point(.5,.5);
 assert(!wheel(b.c,b.x,b.y).defaultPrevented&&!wheel(h.c,h.x,h.y).defaultPrevented&&!wheel(surface(),10,10).defaultPrevented,'layout blank space consumed wheel');
 assert(wheel(p.c,p.x,p.y).defaultPrevented,'layout character wheel not consumed');await pause(50);assert(zoom()>1,'layout wheel did not zoom');
 const zoomBefore=mascot().getBoundingClientRect();await range(50);const zoomAfter=mascot().getBoundingClientRect();close(zoomAfter.bottom,zoomBefore.bottom,'zoom moved character feet');close(zoomAfter.left+zoomAfter.width/2,zoomBefore.left+zoomBefore.width/2,'zoom moved character anchor');const p2=point(),beforeDrag=mascot().getBoundingClientRect();const bubble=document.querySelector('[data-native-interactive="draggable_wrapper_bubble"]'),bubbleBefore=bubble.getBoundingClientRect();
 pointer(p2.c,'pointerdown',p2.x,p2.y);pointer(p2.c,'pointermove',p2.x-900,p2.y-300);pointer(p2.c,'pointerup',p2.x-900,p2.y-300);await pause(60);
 close(mascot().getBoundingClientRect().left,beforeDrag.left-900,'layout character drag did not move freely inside monitor');close(bubble.getBoundingClientRect().left,bubbleBefore.left,'layout character drag moved bubble');assert(clicks===1,'layout gesture triggered dialogue');
 const edit=bubble.querySelector('[data-no-drag]'),br=bubble.getBoundingClientRect();pointer(edit,'pointerdown',br.left+10,br.top+10);pointer(edit,'pointermove',30,40);pointer(edit,'pointerup',30,40);await pause(40);close(bubble.getBoundingClientRect().left,20,'bubble cannot reach monitor edge');
 const cancel=point(),saved=JSON.stringify(localStorage.getItem('elaina_layout_offsets'));pointer(cancel.c,'pointerdown',cancel.x,cancel.y);pointer(cancel.c,'pointercancel',cancel.x,cancel.y);pointer(cancel.c,'pointermove',cancel.x+100,cancel.y);pointer(cancel.c,'pointerup',cancel.x+100,cancel.y);await pause(40);assert(JSON.stringify(localStorage.getItem('elaina_layout_offsets'))===saved,'cancelled drag moved layout');
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await pause(350);assert(!slider()&&!document.querySelector('[data-native-interactive="companion_layout_controls"]'),'Escape did not lock zoom');
 checkWrappers(false);
 const z=zoom();const locked=point();wheel(locked.c,locked.x,locked.y);await pause(50);assert(zoom()===z,'locked layout still zooms');
 const persisted=localStorage.getItem('elaina_layout_offsets');remount();await pause(600);assert(localStorage.getItem('elaina_layout_offsets')===persisted&&zoom()===z&&!slider(),'reload lost layout/lock');
 const rebase=rebaseDesktopScene({x:200,y:100,width:850,height:650,scale:2},{x:-1920,y:-200,width:2560,height:933.333,scale:1.5},{x:-40,y:10},.5);
 close((-1920+(2560+rebase.position.x-350*rebase.zoom)*1.5),(200+(850-40-350*.5)*2),'mixed DPI rebase');
 const d=new Uint8ClampedArray(4*4*4);for(let y=0;y<4;y++)for(const x of [0,3])d[(y*4+x)*4+3]=255;assert(alphaRuns(d,4,4).length===2,'runs do not merge or bridge hole');
 change({mascotOnlyCapture:true});await pause(350);assert(updates.filter(u=>u.object_id==='renderer.mascot').at(-1).hit_regions.length===0,'capture retained character hits');
 checkWrappers(false,true);
 change({});await pause(100);denyDesktop=true;maximized=false;layout().click();await wait(()=>document.querySelector('[role="status"]')?.textContent.includes('无法扩展'));assert(!slider(),'failed maximize entered layout');denyDesktop=false;maximized=true;
 // Switch to secondary monitor and verify persistent monitor restore across remount.
 layout().click();await wait(()=>slider());await pause(200);
 const switchBtn=[...document.querySelectorAll('[data-native-interactive="companion_layout_controls"] button')].find(btn=>btn.textContent?.includes('切换屏幕'));
 assert(!!switchBtn,'multi-monitor switch button missing');
 switchBtn.click();await pause(350);
 assert(native.x===-1920&&native.y===-200&&native.scale===1.5,'monitor switch did not migrate to secondary native-DPI display');
 assert(JSON.parse(localStorage.getItem('elaina_companion_monitor')).name==='left','monitor switch did not persist chosen monitor');
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await pause(200);
 root.unmount();await pause(100);assert(HitRegionRegistry.getAll().length===0,'unmount leaked hit regions');
 const next=createRoot(document.getElementById('root'));next.render(<React.StrictMode><Fixture/></React.StrictMode>);await wait(()=>document.querySelector('canvas'));await pause(450);
 assert(native.x===-1920&&native.width===1920&&native.height===1280&&shellDesktop&&!slider(),'StrictMode remembered monitor restore failed');
 // A legacy custom layout on the taller dual-screen desktop must retain the
 // bar/character separation when the remaining display has a smaller height.
 localStorage.setItem('elaina_layout_viewport',JSON.stringify({width:3840,height:1400}));
 localStorage.setItem('elaina_layout_offsets',JSON.stringify({badges:{x:-25,y:480},mascot:{x:-20,y:-10}}));
 localStorage.setItem('elaina_companion_zoom','0.6');localStorage.setItem('elaina_companion_position',JSON.stringify({x:-30,y:-40}));
 remount();await pause(600);
 const separation=()=>{const a=badges().getBoundingClientRect(),b=mascot().getBoundingClientRect();return {x:a.left-b.left,y:a.top-b.top};};
 const dual=separation(),edited=localStorage.getItem('elaina_layout_offsets');
 const single=async()=>{Object.assign(native,{width:1920,height:900});resize();await pause(600);};
 await single();close(separation().x,dual.x,'dual-to-single status bar relative x');close(separation().y,dual.y,'dual-to-single status bar relative y');
 assert(localStorage.getItem('elaina_layout_offsets')===edited,'display switch rewrote custom offsets');
 remount();await pause(600);close(separation().y,dual.y,'single-screen reload changed status bar separation');
 Object.assign(native,{width:3840,height:1400});resize();await pause(600);close(separation().y,dual.y,'single-to-dual status bar separation');
 await single();close(separation().y,dual.y,'repeated display switch accumulated drift');
 // Start the application on the smaller screen with only legacy preferences.
 localStorage.setItem('elaina_layout_viewport',JSON.stringify({width:3840,height:1400}));
 localStorage.setItem('elaina_layout_offsets',edited);remount();await pause(600);close(separation().y,dual.y,'legacy dual-screen layout loaded on single screen');
 localStorage.setItem('elaina_layout_viewport',JSON.stringify({width:3840,height:1400,badgesAnchorHeight:-10}));
 remount();await pause(600);close(separation().y,dual.y,'invalid anchor did not fall back to legacy viewport');
 localStorage.setItem('elaina_layout_viewport','{invalid');remount();await pause(600);
 assert(localStorage.getItem('elaina_layout_offsets')===edited&&zoom()===0.6,'invalid viewport metadata discarded custom layout');
 layout().click();await wait(()=>slider());await pause(350);
 document.querySelector('[data-native-interactive="companion_layout_controls"] button').click();await pause(80);
 close(badges().getBoundingClientRect().top,15,'reset did not establish current top placement');
 assert(JSON.parse(localStorage.getItem('elaina_layout_viewport')).badgesAnchorHeight===innerHeight,'reset did not persist current anchor');
 window.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await pause(350);
 const settledResetTop=badges().getBoundingClientRect().top;remount();await pause(600);
 close(badges().getBoundingClientRect().top,settledResetTop,'reset layout changed on reload');
 next.unmount();await pause(80);
 assert(!unexpected.length&&!errors.length,'unexpected IPC/runtime errors '+JSON.stringify({unexpected,errors}));
 const evidence={passed:true,clicks,drags,alphaRegions:regions.length,checks:['transparent margins and interior holes reject click/drag/wheel','native mask excludes transparent pixels','normal mode wheel lock','opaque click and scene drag','virtual desktop union with negative origins and full monitor height','screen position and restore-size preservation including status bar','layout-only character zoom','character-only independent layout movement','bubble placement beyond old window','cancel and Escape cleanup','saved layout and capture suppression','mixed-DPI coordinate rebasing','native rejection stays usable','dual-to-single and repeated display switches preserve status bar separation','legacy custom layouts and reload retain status bar anchor'],limits:['Native APIs mocked; OS compositor and physical multi-monitor behavior unverified']};
 document.body.innerHTML='<pre id="evidence"></pre>';document.getElementById('evidence').textContent=JSON.stringify(evidence);
})().catch(error=>{const pre=document.createElement('pre');pre.id='evidence';pre.textContent=JSON.stringify({passed:false,error:String(error),stack:error.stack,drags,clicks,native,sizes,positions,unexpected,errors});document.body.append(pre);});
`);
// The actual browser viewport must contain the simulated desktop, otherwise
// IntersectionObserver correctly suspends the off-screen character canvas.
const result = await runDomFixture(fixture, {
  stylesheet: { path: '/style.css', content: css },
  browserArgs: [
    '--virtual-time-budget=30000',
    '--window-size=3840,1600',
  ],
});
console.log(JSON.stringify(result, null, 2));
if (!result.passed) throw Error(result.error);
