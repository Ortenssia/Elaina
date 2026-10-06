import {readFileSync,writeFileSync,mkdtempSync,existsSync,rmSync} from 'node:fs';
import {resolve,join,sep,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {tmpdir} from 'node:os';
import {createServer} from 'node:http';
import {spawn} from 'node:child_process';
import {build} from 'vite';

// Actual controls, settings controller and command bus; isolated mock persistence.
const web=resolve(dirname(fileURLToPath(import.meta.url)),'..');
const fixture=mkdtempSync(join(tmpdir(),'elaina-tts-export-'));
const source=(file)=>JSON.stringify(join(web,'src',file).replaceAll('\\','/'));
const browser=process.env.ELAINA_TEST_BROWSER||(process.platform==='win32'
 ?join(process.env['ProgramFiles(x86)'],'Microsoft/Edge/Application/msedge.exe'):'chromium');
const screenshot=process.env.ELAINA_TTS_EXPORT_SCREENSHOT;
// Use the real production stylesheet; fixture roots change Tailwind discovery.
const assets=join(web,'dist/assets');
const css=readFileSync(join(assets,readFileSync(join(web,'dist/index.html'),'utf8').match(/<link[^>]+href="\/assets\/([^"/]+\.css)"/)[1]));
writeFileSync(join(fixture,'index.html'),'<html><head><meta charset="utf-8"><link rel="stylesheet" href="/settings.css"></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>');
writeFileSync(join(fixture,'entry.tsx'),`
import React,{useState} from 'react';import{createRoot}from'react-dom/client';
import{TtsExportPanel}from ${source('UI/Settings/TtsExportPanel.tsx')};
const noOp=()=>{};let job=null,starts=0,cancels=0,reads=0,refreshes=0,stage='mount',nextId=1,unavailable=true;
const callbacks=new Map(),listeners=new Map();
const catalog=()=>({type:'style-bert',provider:'style-bert-vits2-jpextra',runtime:'onnx',models:['Elaina/ready',...(!unavailable?['Elaina/new']:[])],unavailable_models:unavailable?['Elaina/new']:[],convertible_models:unavailable?['Elaina/new']:[],supported_languages:['ja'],is_ready:true});
const emit=(value,serialized=false)=>{const payload={id:'event-'+nextId++,source:'runtime.elaina',payload:{schema_id:'elaina.tts.export',job:value}};for(const[id,l]of listeners)callbacks.get(l.handler)?.({id,event:l.event,payload:serialized?JSON.stringify(payload):payload});};
window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:noOp};
window.__TAURI_INTERNALS__={transformCallback:fn=>{const id=nextId++;callbacks.set(id,fn);return id;},unregisterCallback:noOp,invoke:async(name,args)=>{
 if(name==='plugin:event|listen'){const id=nextId++;listeners.set(id,args);return id;}
 if(name==='plugin:event|unlisten'){listeners.delete(args.eventId);return;}
 if(name!=='dispatch_app_command')throw Error(name);const c=args.command;let payload;
 if(c.payload.scope==='tts_export'){reads++;payload=job;}
 else if(c.payload.scope==='tts_models'){refreshes++;payload=[catalog()];}
 else if(c.payload.action==='start_tts_export'){
  if(job?.status==='running')throw Error('already running');starts++;job={id:'job-'+starts,model:c.payload.model,status:'running',phase:'queued',message:'queued',log_path:'fixture.log',log_tail:'fixture log'};
  payload={...job};job={...job,phase:'optimizing',message:'optimizing graph'};emit(job);
  await new Promise(r=>setTimeout(r,100));
 }else if(c.payload.action==='cancel_tts_export'){
  if(c.payload.job_id!==job.id)throw Error('wrong cancellation id');cancels++;job={...job,status:'cancelled',phase:'cancelled',message:'cancelled safely'};emit(job,true);payload={success:true};
 }else throw Error('unexpected command '+JSON.stringify(c));
 return {ok:true,payload};
}};
function Fixture(){const[visible,setVisible]=useState(true);const[models,setModels]=useState(catalog());return <main className="elaina-settings" style={{padding:24,background:'#180f2b',color:'var(--elaina-text-main)'}}><button id="toggle" onClick={()=>setVisible(v=>!v)}>toggle settings</button>{visible&&<TtsExportPanel catalog={models} selectedModel="Elaina/new" onCatalogChange={entries=>setModels(entries[0])}/>}<p id="models">{models.models.join(',')}</p></main>;}
createRoot(document.getElementById('root')).render(<React.StrictMode><Fixture/></React.StrictMode>);
const pause=()=>new Promise(r=>setTimeout(r,30));
const assert=(v,m)=>{if(!v)throw Error(m);};
const wait=async(fn)=>{for(let i=0;i<120;i++){if(fn())return;await pause();}throw Error('condition timeout');};
const button=text=>Array.from(document.querySelectorAll('button')).find(b=>b.textContent===text);
const progress=()=>document.querySelector('[role=progressbar]');
(async()=>{
 await wait(()=>button('开始转换')&&reads>0&&listeners.size===1);
 assert(document.querySelector('[aria-label="待转换权重"]').dataset.value==='Elaina/new','wrong initial weight');
 stage='start';button('开始转换').click();await wait(()=>starts===1&&progress()&&!button('取消转换').disabled);
 assert(button('开始转换').disabled,'duplicate conversion allowed');assert(progress().getAttribute('aria-valuetext')==='optimizing graph','late command ACK regressed progress');
 stage='reopen';document.getElementById('toggle').click();await wait(()=>!progress());assert(cancels===0,'closing settings cancelled runtime job');
 document.getElementById('toggle').click();await wait(()=>progress()&&listeners.size===1);assert(starts===1,'reopen launched another export');
 stage='cancel';button('取消转换').click();await wait(()=>!progress()&&!button('开始转换').disabled);assert(cancels===1,'cancel missing');assert(document.body.innerText.includes('cancelled safely'),'serialized terminal event ignored');
 stage='failure';button('开始转换').click();await wait(()=>starts===2&&progress()&&!button('取消转换').disabled);
 job={...job,status:'failed',phase:'failed',message:'conversion failed; retry available',log_tail:'fixture stack trace'};emit(job);await wait(()=>!progress()&&!button('开始转换').disabled);
 assert(document.body.textContent.includes('fixture stack trace'),'diagnostic log missing');
 stage='retry';button('开始转换').click();await wait(()=>starts===3&&progress()&&!button('取消转换').disabled);
 unavailable=false;job={...job,status:'finished',phase:'finished',message:'conversion complete'};emit(job);await wait(()=>!progress()&&document.getElementById('models').textContent.includes('Elaina/new'));
 emit({...job,status:'running',phase:'queued',message:'stale running'});await pause();assert(!progress(),'late event reopened terminal job');
 assert(!button('开始转换'),'converted weight remains convertible');assert(refreshes===1,'completion did not refresh exactly once');
 const p=document.createElement('pre');p.id='evidence';p.textContent=JSON.stringify({passed:true,starts,cancels,refreshes,checks:['actual UI/controller/protocol bus','running locks controls','late ACK cannot regress progress','close/reopen resumes without cancellation','object and serialized events','cancel then retry','failure logs and retry','completion catalog refresh','terminal state monotonic','no auto-activation']});document.body.append(p);
})().catch(e=>{const p=document.createElement('pre');p.id='evidence';p.textContent=JSON.stringify({passed:false,error:String(e),stage,body:document.body.innerText.slice(0,500)});document.body.append(p);});
`);
let server;
const profile=mkdtempSync(join(tmpdir(),'elaina-tts-export-browser-'));
try {
 const out=join(fixture,'dist');await build({root:fixture,configFile:join(web,'vite.config.ts'),logLevel:'warn',build:{outDir:out,emptyOutDir:true,rollupOptions:{input:{index:join(fixture,'index.html')}}}});
 server=createServer((req,res)=>{const url=new URL(req.url,'http://localhost');if(url.pathname==='/settings.css'){res.setHeader('Content-Type','text/css');return res.end(css);}const file=resolve(out,'.'+(url.pathname==='/'?'/index.html':url.pathname));if(!file.startsWith(out+sep)||!existsSync(file)){res.writeHead(404);return res.end();}res.setHeader('Content-Type',file.endsWith('.js')?'application/javascript':file.endsWith('.css')?'text/css':'text/html');res.end(readFileSync(file));});
 await new Promise(r=>server.listen(0,'127.0.0.1',r));let output='',errors='';
 await new Promise((done,fail)=>{const child=spawn(browser,['--headless=new','--disable-gpu','--no-first-run','--disable-background-networking', '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1','--user-data-dir='+profile,'--virtual-time-budget=12000','--window-size=1000,1100',...(screenshot?['--screenshot='+screenshot]:[]),'--dump-dom',`http://127.0.0.1:${server.address().port}/`],{windowsHide:true,stdio:['ignore','pipe','pipe']});child.stdout.on('data',b=>output+=b);child.stderr.on('data',b=>errors+=b);child.on('error',fail);const timer=setTimeout(()=>{child.kill();fail(Error('browser timeout'));},45000);child.on('close',code=>{clearTimeout(timer);code===0?done():fail(Error('browser exit '+code));});});
 const match=output.match(/<pre id="evidence">([^<]+)<\/pre>/);if(!match)throw Error('No browser evidence: '+errors.slice(-1000));
 const result=JSON.parse(match[1].replaceAll('&amp;','&').replaceAll('&quot;','"').replaceAll('&gt;','>').replaceAll('&lt;','<'));console.log(JSON.stringify(result,null,2));if(!result.passed)throw Error(result.error);
} finally {
 if(server)await new Promise(r=>server.close(r));for(const p of [fixture,profile])try{rmSync(p,{recursive:true,force:true,maxRetries:5,retryDelay:100});}catch{}
}
