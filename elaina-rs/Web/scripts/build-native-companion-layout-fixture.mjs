import {build} from 'esbuild';
import {resolve,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
const web=resolve(dirname(fileURLToPath(import.meta.url)),'..');
const source=p=>JSON.stringify(resolve(web,'src',p).replaceAll('\\','/'));
if(!process.argv[2])throw Error('Pass an output JS path');
await build({stdin:{resolveDir:web,loader:'tsx',contents:`
import React,{useRef,useState} from 'react';import{createRoot}from'react-dom/client';
import CompanionStage from ${source('UI/CompanionStage.tsx')};
import{useWindowShell}from ${source('Service/useWindowShell.ts')};
import{commandBus}from ${source('Service/commandBus.ts')};
const CLOSED_MOUTH_SIGNAL={read:()=>0};
import{getCurrentWindow,Window,availableMonitors,LogicalSize}from'@tauri-apps/api/window';
const original=window.__TAURI_INTERNALS__.invoke.bind(window.__TAURI_INTERNALS__);
const emit=(event,payload)=>original('plugin:event|emit',{event,payload});
const step=(name,extra={})=>emit('layout-smoke-step',{name,time:performance.now(),dpr:devicePixelRatio,viewport:[innerWidth,innerHeight],...extra});
const noop=()=>{};const errors=[];window.addEventListener('error',e=>errors.push(e.message));window.addEventListener('unhandledrejection',e=>errors.push(String(e.reason)));
const sprite='data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="330" height="500"><rect x="70" y="30" width="190" height="440" fill="purple"/></svg>');
commandBus.loadMascotLayout=async()=>({canvas_width:330,canvas_height:500,cache_dir:'fixture',layers:[{name:'body',filename:'body.svg',x:0,y:0,width:330,height:500,depth:.5,z_index:0}]});
commandBus.getHitZones=async()=>[];commandBus.updateWindowClickThrough=async()=>{};
const NativeImage=window.Image;window.Image=class extends NativeImage {set src(value){super.src=String(value).includes('fixture')?sprite:value;}get src(){return super.src;}};
for(const name of ['setSize','setPosition','maximize','unmaximize','innerSize','innerPosition','scaleFactor']){
 const call=Window.prototype[name];Window.prototype[name]=async function(...args){await step('invoke',{method:name,args});const result=await call.apply(this,args);await step('returned',{method:name,result});return result;};
}
const pause=ms=>new Promise(r=>setTimeout(r,ms));let beats=0;const clock=setInterval(()=>beats++,50);
const wait=async(fn,label)=>{for(let i=0;i<200;i++){if(fn())return;await pause(50);}throw Error('timeout '+label);};
let remount,enterCompanion,startupReady=false;function Fixture(){
 const[key,setKey]=useState(0);remount=()=>setKey(k=>k+1);
 const[loading,setLoading]=useState(true);enterCompanion=()=>setLoading(false);
 const shell=useWindowShell({alwaysOnTop:false,startupVisible:loading});startupReady=loading&&shell.isWindowReady;
 const refs={cameraPreviewRef:useRef(null),cameraVideoRef:useRef(null),chatPanelRef:useRef(null),controlBarRef:useRef(null),headerBadgesRef:useRef(null)};
 const model={isDesktop:shell.isDesktop,hasActiveAudio:false,buildMark:'native-fixture',bubbleActionText:'',bubbleText:'layout',bubbleSubtitleText:'',bubbleVisible:true,cameraOpen:false,currentSkinPath:'fixture',skinRenderRevision:0,submissionLocked:false,inputText:'',intimacy:10,isControlsVisible:true,keyboardOpen:false,mascotMood:'Normal',mascotRenderScale:2,mascotOnlyCapture:false,companionCaptureSuppressed:false,mediaBusy:false,micActive:false,motionGroup:'Idle',mouthSignal:CLOSED_MOUTH_SIGNAL,showSettings:false,statusText:'ready',systemNotice:'',userBubbleText:'',userBubbleVisible:false,voiceEnabled:false,ttsServices:[],activeCapabilityBubbles:new Map()};
 const actions=new Proxy({},{get:()=>noop});return !loading&&shell.isWindowReady?<CompanionStage key={key} model={model} refs={refs} actions={actions}/>:null;
}
(async()=>{
 localStorage.clear();localStorage.setItem('elaina_desktop_layout','true');localStorage.setItem('elaina_layout_offsets',JSON.stringify({badges:{x:-5000,y:0},chatPanel:{x:-5000,y:0},controlBar:{x:5000,y:300},bubble:{x:0,y:-3000}}));await step('start',{dpr:devicePixelRatio,viewport:[innerWidth,innerHeight]});
 const host=document.createElement('div');host.style.cssText='position:fixed;inset:0';document.body.append(host);const root=createRoot(host);root.render(<React.StrictMode><Fixture/></React.StrictMode>);
 await wait(()=>startupReady,'normal loading window');await pause(400);
 if(await getCurrentWindow().isMaximized()||innerWidth>851||innerHeight>651)throw Error('loading expanded to desktop');
 if(host.querySelector('canvas'))throw Error('companion mounted inside loading viewport');
 if(!localStorage.getItem('elaina_layout_offsets').includes('-5000')||localStorage.getItem('elaina_desktop_layout')!=='true')throw Error('loading rewrote persisted desktop layout');
 await step('loading_window_ready');enterCompanion();
 await wait(()=>host.querySelector('canvas'),'canvas');await pause(600);await step('scene_ready',{dpr:devicePixelRatio,viewport:[innerWidth,innerHeight],monitors:await availableMonitors()});
 const recovered=localStorage.getItem('elaina_layout_offsets');if(recovered.includes('-5000')||recovered.includes('5000')||recovered.includes('-3000'))throw Error('old offsets not repaired');
 const before=host.querySelector('[data-native-interactive="draggable_wrapper_mascot"]').getBoundingClientRect();
 host.querySelector('button[title^="微调UI布局"]').click();await step('layout_clicked');
 await wait(()=>host.querySelector('[data-native-interactive="companion_layout_controls"]'),'layout controls');
 await pause(700);const after=host.querySelector('[data-native-interactive="draggable_wrapper_mascot"]').getBoundingClientRect();
 const controls=host.querySelector('[data-native-interactive="companion_layout_controls"]').getBoundingClientRect();
 if(controls.right>innerWidth+1||controls.left<0||controls.top<0||controls.bottom>innerHeight+1)throw Error('layout controls outside WebView');
 const count=beats;await pause(250);if(beats<=count)throw Error('event loop stopped');
 await step('layout_ready');host.querySelector('[data-native-interactive="companion_layout_controls"] button:nth-child(2)').click();await pause(300);
 if(host.querySelector('[data-native-interactive="companion_layout_controls"]'))throw Error('Save layout failed');
 localStorage.setItem('elaina_companion_position',JSON.stringify({x:3500,y:-3200}));remount();await pause(600);
 const monitors=await availableMonitors(),origin=await getCurrentWindow().innerPosition();
 for(const id of ['badges','chatPanel','controlBar','bubble','userBubble','mascot']){
  const r=host.querySelector('[data-native-interactive="draggable_wrapper_'+id+'"]').getBoundingClientRect();
  for(const [x,y] of [[r.left,r.top],[r.right-1,r.top],[r.left,r.bottom-1],[r.right-1,r.bottom-1]]){
   const px=origin.x+x*devicePixelRatio,py=origin.y+y*devicePixelRatio;
   if(!monitors.some(m=>px>=m.position.x-1&&px<m.position.x+m.size.width+1&&py>=m.position.y-1&&py<m.position.y+m.size.height+1))throw Error('widget outside real monitor: '+id);
  }
 }
 if(JSON.parse(localStorage.getItem('elaina_companion_position')).x!==0)throw Error('lost whole scene was not restored as a group');
 const saved=localStorage.getItem('elaina_layout_offsets');remount();await pause(600);if(localStorage.getItem('elaina_layout_offsets')!==saved)throw Error('repaired layout not stable on remount');
 // Exercise actual native/WebView height changes on the private desktop. The
 // geometry contract is shared with monitor removal, without altering displays.
 const nativeWindow=getCurrentWindow();await nativeWindow.setSize(new LogicalSize(1000,1000));
 await wait(()=>Math.abs(innerHeight-1000)<=1,'larger native viewport');await pause(400);
 localStorage.setItem('elaina_layout_viewport',JSON.stringify({width:innerWidth,height:innerHeight}));
 localStorage.setItem('elaina_layout_offsets',JSON.stringify({badges:{x:-25,y:innerHeight-965},mascot:{x:-20,y:-10}}));
 localStorage.setItem('elaina_companion_zoom','0.6');localStorage.setItem('elaina_companion_position',JSON.stringify({x:0,y:0}));
 remount();await pause(600);
 const separation=()=>{const a=host.querySelector('[data-native-interactive="draggable_wrapper_badges"]').getBoundingClientRect(),b=host.querySelector('[data-native-interactive="draggable_wrapper_mascot"]').getBoundingClientRect();return{x:a.left-b.left,y:a.top-b.top};};
 const largerSeparation=separation(),custom=localStorage.getItem('elaina_layout_offsets');
 const sameSeparation=label=>{const actual=separation();if(Math.abs(actual.x-largerSeparation.x)>1||Math.abs(actual.y-largerSeparation.y)>1)throw Error(label+': '+JSON.stringify({largerSeparation,actual}));};
 await nativeWindow.setSize(new LogicalSize(1000,800));await wait(()=>Math.abs(innerHeight-800)<=1,'smaller native viewport');await pause(600);sameSeparation('native height shrink changed status bar separation');
 if(localStorage.getItem('elaina_layout_offsets')!==custom)throw Error('native resize rewrote edited layout');
 remount();await pause(600);sameSeparation('native smaller viewport remount');
 await nativeWindow.setSize(new LogicalSize(1000,1000));await wait(()=>Math.abs(innerHeight-1000)<=1,'restored native viewport');await pause(600);sameSeparation('native height restore accumulated drift');
 if(errors.length)throw Error(errors.join(';'));
 await emit('layout-smoke-result',{passed:true,loadingStayedWindowed:true,desktopRestoreDeferred:true,recoveredOnRemount:true,statusBarSeparationPreserved:true,largerSeparation,method:'private_desktop_real_tauri',beats,before,after,dpr:devicePixelRatio,viewport:[innerWidth,innerHeight],nativeSize:await getCurrentWindow().innerSize()});root.unmount();clearInterval(clock);
})().catch(async error=>{clearInterval(clock);await emit('layout-smoke-result',{passed:false,error:String(error),errors,beats,dpr:devicePixelRatio,viewport:[innerWidth,innerHeight],status:document.body.textContent.slice(-900)});});
`},bundle:true,format:'iife',jsx:'automatic',define:{'process.env.NODE_ENV':'"development"'},outfile:process.argv[2]});
