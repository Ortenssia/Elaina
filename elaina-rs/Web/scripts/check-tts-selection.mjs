import {readFileSync,writeFileSync,mkdtempSync,existsSync,rmSync} from 'node:fs';
import {resolve,join,sep,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {tmpdir} from 'node:os';
import {createServer} from 'node:http';
import {spawn} from 'node:child_process';
import {build} from 'vite';

// Actual controls, settings controller and command bus; isolated mock persistence.
const web=resolve(dirname(fileURLToPath(import.meta.url)),'..');
const fixture=mkdtempSync(join(tmpdir(),'elaina-tts-selection-'));
const source=(file)=>JSON.stringify(join(web,'src',file).replaceAll('\\','/'));
const browser=process.env.ELAINA_TEST_BROWSER||(process.platform==='win32'
 ?join(process.env['ProgramFiles(x86)'],'Microsoft/Edge/Application/msedge.exe'):'chromium');
const screenshot=process.env.ELAINA_TTS_SELECTION_SCREENSHOT;
// Use the real production stylesheet; fixture roots change Tailwind discovery.
const assets=join(web,'dist/assets');
const css=readFileSync(join(assets,readFileSync(join(web,'dist/index.html'),'utf8').match(/<link[^>]+href="\/assets\/([^"/]+\.css)"/)[1]));
writeFileSync(join(fixture,'index.html'),'<html><head><meta charset="utf-8"><link rel="stylesheet" href="/settings.css"></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>');
writeFileSync(join(fixture,'entry.tsx'),`
import React,{useState} from 'react';import{createRoot}from'react-dom/client';
import{SettingsTabGeneral}from ${source('UI/Settings/SettingsTabGeneral.tsx')};
const noOp=()=>{};let activations=[];let stage='mount';const errors=[];window.addEventListener('error',e=>errors.push(e.message));
const catalog={type:'style-bert',provider:'style-bert-vits2-jpextra',runtime:'onnx',models:['Elaina/ready'],unavailable_models:['Elaina/unexported'],supported_languages:['ja'],is_ready:true};
const gpt={type:'gpt-sovits',provider:'gpt-sovits-v2proplus',gpt_weights:['a.ckpt','b.ckpt'],sovits_weights:['a.pth','b.pth'],default_or_recommended_pair:['a.ckpt','a.pth'],supported_languages:['ja'],is_ready:true,missing_folders:[]};
const config={providers:{},reason_primary:{provider:'',model:''},reason_backup:{provider:'',model:''},vision_primary:{provider:'',model:''},asr_primary:{provider:'',model:''},tts_primary:{provider:'style-bert-vits2-jpextra',model:'Elaina/unexported'},companion:{tts_speech_language:'ja'}};
const groups=[{provider:'Style-Bert-VITS2-JPEXTRA',models:[{id:'Elaina/ready'}]},{provider:'GPT-SoVITS-V2ProPlus',models:[{id:'a.ckpt | a.pth'}]}];
const props={tab:'models',runtimeConfig:config,registeredProviders:[],registeredCapabilities:[],catalog:{providers:{}},catalogLoading:false,syncingState:{},syncingAll:false,ttsProviderMatrix:[],
 onUpdateMemoryBudget:noOp,onUpdateAgentLimit:noOp,onUpdateProvider:noOp,onUpdateCompanion:noOp,onRouteModelOptions:()=>[],onRouteModelGroups:key=>key==='tts_primary'?groups:[],
 onUpdateRoute:noOp,onAddProvider:noOp,onDeleteProvider:noOp,onRenameProvider:noOp,onSyncProvider:noOp,onSyncAllProviders:noOp,onCommitManualModel:noOp,catalogEntryFor:()=>undefined,
 getTtsCatalogEntry:provider=>provider.toLowerCase().startsWith('style-bert')?catalog:gpt,onActivateTtsProvider:(...args)=>activations.push(args),ttsActivationState:null,
 voiceRuntimeMode:{status:null,error:null,busy:false,refresh:noOp,save:noOp,restart:noOp},ttsServiceBusy:false,navigationProps:{getEditableConfig:()=>({chapters:[],tabs:{}})}};
createRoot(document.getElementById('root')).render(<main className="elaina-settings" style={{background:'#180f2b',color:'var(--elaina-text-main)',padding:24}}><SettingsTabGeneral {...props}/></main>);
const pause=()=>new Promise(r=>setTimeout(r,30));
const assert=(v,m)=>{if(!v)throw Error(m);};
const wait=async(fn)=>{for(let i=0;i<100;i++){if(fn())return;await pause();}throw Error('condition timeout');};
const selectTrigger=target=>typeof target==='string'?Array.from(document.querySelectorAll('[data-name="'+target+'"],[role="combobox"][aria-label="'+target+'"]')).find(e=>!e.closest('[hidden]'))??null:target;
const optionsOf=async target=>{const t=selectTrigger(target);if(!t||t.disabled)return[];if(t.dataset.state!=='open'){t.click();await pause()}const list=Array.from(document.querySelectorAll('[role="option"]')).map(o=>({value:o.dataset.value,disabled:o.hasAttribute('data-disabled'),text:o.textContent,textContent:o.textContent}));(document.activeElement??document.body).dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await pause();return list};
const waitOptions=async(target,test,message='option condition timeout')=>{for(let i=0;i<90;i++){if(test(await optionsOf(target)))return;await pause()}throw Error(message+' '+String(test))};
const pick=async(target,value)=>{const t=selectTrigger(target);if(!t)throw Error('missing select '+target);if(t.dataset.state!=='open')t.click();let option;for(let i=0;i<90&&!option;i++){await pause();option=Array.from(document.querySelectorAll('[role="option"]')).find(o=>o.dataset.value===value)}if(!option)throw Error('missing option '+value+' in '+target);option.click();await pause()};
const select=name=>document.querySelector('select[name="'+name+'"]');
const change=async(name,value)=>{const e=select(name);assert(e,'missing '+name);e.value=value;e.dispatchEvent(new Event('change',{bubbles:true}));await pause();};
const activate=()=>Array.from(document.querySelectorAll('button')).find(b=>b.textContent==='启动并应用'||b.textContent==='重新验证');
(async()=>{
 await wait(()=>selectTrigger('tts_primary_model'));
 assert((await optionsOf('tts_primary_model')).length===2,'engine menu lists exactly the two engines');
 assert(!(await optionsOf('tts_primary_model')).some(o=>o.text.includes('Elaina/')),'weights leaked into category');
 assert(select('tts_primary_weight').selectedOptions[0].disabled,'stale ONNX weight selectable');
 assert(activate().disabled,'stale weight can activate');
 await change('tts_primary_weight','Elaina/ready');assert(!activate().disabled,'exported weight blocked');activate().click();await pause();
 assert(activations[0][1]==='Elaina/ready','concrete weight not sent');
 assert(config.tts_primary.model==='Elaina/unexported','draft saved before activation');
 stage='switch GPT';await pick('tts_primary_model','GPT-SoVITS-V2ProPlus');await wait(()=>select('tts_primary_gpt_weight'));
 assert(!select('tts_primary_weight'),'style weight leaked into GPT');
 await change('tts_primary_gpt_weight','b.ckpt');await change('tts_primary_sovits_weight','b.pth');activate().click();await pause();
 assert(activations[1][1]==='b.ckpt | b.pth','GPT weights not sent');
 stage='switch Style';await pick('tts_primary_model','Style-Bert-VITS2-JPEXTRA');await wait(()=>select('tts_primary_weight'));
 assert(select('tts_primary_weight').value==='Elaina/ready','switch used unavailable default');
 assert(Array.from(select('tts_primary_weight').options).find(o=>o.value==='Elaina/unexported').disabled,'unexported weight selectable after switch');
 const p=document.createElement('pre');p.id='evidence';p.textContent=JSON.stringify({passed:true,activations,checks:['engine category and nested weights','unexported weights disabled','stale activation prevented','valid weight dispatch','GPT pair selection','draft does not persist before activation']});document.body.append(p);
})().catch(e=>{const p=document.createElement('pre');p.id='evidence';p.textContent=JSON.stringify({passed:false,error:String(e),stage,errors,body:document.body.innerText.slice(0,350)});document.body.append(p);});
`);
let server;
const profile=mkdtempSync(join(tmpdir(),'elaina-tts-selection-browser-'));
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
