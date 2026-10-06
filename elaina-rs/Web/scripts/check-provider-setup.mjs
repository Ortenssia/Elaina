import {readFileSync,writeFileSync,mkdtempSync,existsSync,rmSync} from 'node:fs';
import {resolve,join,sep,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {tmpdir} from 'node:os';
import {createServer} from 'node:http';
import {spawn} from 'node:child_process';
import {build} from 'vite';

// Actual controls, settings controller and command bus; isolated mock persistence.
const web=resolve(dirname(fileURLToPath(import.meta.url)),'..');
const fixture=mkdtempSync(join(tmpdir(),'elaina-provider-'));
const source=(file)=>JSON.stringify(join(web,'src',file).replaceAll('\\','/'));
const browser=process.env.ELAINA_TEST_BROWSER||(process.platform==='win32'
 ?join(process.env['ProgramFiles(x86)'],'Microsoft/Edge/Application/msedge.exe'):'chromium');
const screenshot=process.env.ELAINA_PROVIDER_SCREENSHOT;
// Use the real production stylesheet; fixture roots change Tailwind discovery.
const assets=join(web,'dist/assets');
const css=readFileSync(join(assets,readFileSync(join(web,'dist/index.html'),'utf8').match(/<link[^>]+href="\/assets\/([^"/]+\.css)"/)[1]));
writeFileSync(join(fixture,'index.html'),'<html><head><meta charset="utf-8"><link rel="stylesheet" href="/settings.css"></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>');
writeFileSync(join(fixture,'entry.tsx'),`
import React,{useState,useEffect} from 'react';import{createRoot}from'react-dom/client';
import ProviderSetupWindow from ${source('UI/Settings/ProviderSetupWindow.tsx')};
import{useProviderSettings}from ${source('Service/settings/providerSettings.ts')};
import{useSettingsAutosave}from ${source('Service/settings/useSettingsAutosave.ts')};
const noOp=()=>{};const notices=[];const notice=(text)=>notices.push(text);const confirmAction=async()=>true;
let saved={
 reason_primary:{provider:'MainmodelAPI',model:'deepseek-flash'},reason_backup:{provider:'Backup',model:'fixture'},
 vision_primary:{provider:'',model:''},asr_primary:{provider:'',model:''},tts_primary:{provider:'fixture-tts',model:'default'},
 providers:{MainmodelAPI:{base_url:'https://example.invalid/v1',api_key:'fixture',timeout_seconds:60,max_tokens:3000,temperature:0.5},
 Backup:{base_url:'https://example.invalid/v1',api_key:'fixture',timeout_seconds:45,max_tokens:2000,temperature:0.2}},
 companion:{skin:'',dialogue:{expansionBias:'balanced',speechLookahead:2},roast:{intervalMinutes:5},alarm_sound:'existing.wav',session_id:'default',mic_mode:'quick',interaction_language:'zh'},
 stardust:{maxBeats:4,speechLookahead:2,worldBookMaxEntries:6,worldBookMaxChars:1800,styleExampleMax:2},traveler:{name:'fixture',persona:''},
 memory:{contextWindowTokens:8192,reservedOutputTokens:1200,systemPromptTokens:1200,minDialogueTokens:500,factsRatio:0.15,loreRatio:0.25,relevantHistoryRatio:0.3,maxLoreChars:3500,maxLoreEntries:16,embeddingProvider:'keep',embeddingModel:'keep-model'},
 agent_runtime:{max_iterations:10,sandbox_dirs:['keep'],execution:{timeout_seconds:123},memory:{max_entries:789}}
};

let writes=0,draft,ctl,autosave,setChild,childVisible=false,opens=0,closed=0,failWrite=false,writeDelay=0,dropAck=false,submits=0,lastRequest,descriptor;
const callbacks=new Map(),listeners=new Map();let nextId=1;
window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:noOp};
window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'provider_setup'},currentWebview:{label:'provider_setup'}},transformCallback:fn=>{const id=nextId++;callbacks.set(id,fn);return id;},unregisterCallback:noOp,invoke:async(name,args)=>{
 if(name==='plugin:event|listen'){const id=nextId++;listeners.set(id,args);return id;}
 if(name==='plugin:event|unlisten'){listeners.delete(args.eventId);return;}
 if(name==='plugin:event|emit_to'){
  if(args.event==='provider-setup-submit'){submits++;lastRequest=args.payload.request;}
  if(dropAck&&args.event==='provider-setup-result')return;
  for(const[id,l]of [...listeners])if(l.event===args.event&&l.target.label===args.target.label)callbacks.get(l.handler)?.({event:args.event,id,payload:args.payload});return;
 }
 if(name==='plugin:window|destroy'){closed++;setChild(false);return;}
 if(name==='plugin:window|start_dragging')return;
 if(name!=='dispatch_app_command')throw Error(name);const c=args.command;
 if(c.kind==='window_open'){descriptor=c.payload.descriptor;opens++;setChild(true);return{ok:true,payload:{}};}
 if(c.kind==='window_close'){setChild(false);return{ok:true,payload:{}};}
 if(c.payload.scope==='runtime_config')return{ok:true,payload:structuredClone(saved)};
 if(c.payload.action==='save_runtime_config'){
  if(writeDelay)await new Promise(r=>setTimeout(r,writeDelay));
  if(failWrite)throw Error('fixture write failure');
  saved=structuredClone(c.payload.config);writes++;return{ok:true,payload:{success:true}};
 }throw Error('unexpected '+JSON.stringify(c.payload));
}};
function Fixture(){
 const[config,setConfig]=useState(()=>structuredClone(saved));const[child,_setChild]=useState(false);setChild=_setChild;draft=config;childVisible=child;
 autosave=useSettingsAutosave(config,true);
 ctl=useProviderSettings({runtimeConfig:config,setRuntimeConfig:setConfig,showSystemNotice:notice,onCatalogChanged:async()=>{},confirmAction,persistProvider:autosave.flush});
 return <><aside><input id="traveler" value={config.traveler.name} onChange={e=>setConfig({...config,traveler:{...config.traveler,name:e.target.value}})}/><button id="open" onClick={ctl.addProvider}>添加供应商</button><p id="save-state">{autosave.state.phase}</p></aside>{child&&<ProviderSetupWindow/>}</>;
}
createRoot(document.getElementById('root')).render(<React.StrictMode><Fixture/></React.StrictMode>);
const wait=async(fn)=>{for(let i=0;i<300;i++){if(fn())return;await new Promise(r=>setTimeout(r,20));}throw Error('condition timeout');};
const pause=ms=>new Promise(r=>setTimeout(r,ms));const assert=(v,message)=>{if(!v)throw Error(message);};
const selectTrigger=target=>typeof target==='string'?Array.from(document.querySelectorAll('[data-name="'+target+'"],[role="combobox"][aria-label="'+target+'"]')).find(e=>!e.closest('[hidden]'))??null:target;
const optionsOf=async target=>{const t=selectTrigger(target);if(!t||t.disabled)return[];if(t.dataset.state!=='open'){t.click();await pause()}const list=Array.from(document.querySelectorAll('[role="option"]')).map(o=>({value:o.dataset.value,disabled:o.hasAttribute('data-disabled'),text:o.textContent,textContent:o.textContent}));(document.activeElement??document.body).dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await pause();return list};
const waitOptions=async(target,test,message='option condition timeout')=>{for(let i=0;i<90;i++){if(test(await optionsOf(target)))return;await pause()}throw Error(message+' '+String(test))};
const pick=async(target,value)=>{const t=selectTrigger(target);if(!t)throw Error('missing select '+target);if(t.dataset.state!=='open')t.click();let option;for(let i=0;i<90&&!option;i++){await pause();option=Array.from(document.querySelectorAll('[role="option"]')).find(o=>o.dataset.value===value)}if(!option)throw Error('missing option '+value+' in '+target);option.click();await pause()};
const input=async(id,value)=>{const e=document.getElementById(id);assert(e,'missing '+id);Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,value);e.dispatchEvent(new Event('input',{bubbles:true}));await pause(25);};
const select=async(id,value)=>{const e=document.getElementById(id);e.value=value;e.dispatchEvent(new Event('change',{bubbles:true}));await pause(25);};
const submit=()=>document.querySelector('form').dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
const button=text=>Array.from(document.querySelectorAll('button')).find(b=>b.textContent===text);
const open=async()=>{document.getElementById('open').click();await wait(()=>document.getElementById('provider-name')&&!button('添加并保存')?.disabled);};
(async()=>{
 await wait(()=>document.getElementById('traveler'));await pause(650);assert(writes===0,'hydration persisted');
 await input('traveler','changed without Save');await wait(()=>writes===1);assert(saved.traveler.name==='changed without Save','automatic edit not saved');
 await open();assert(descriptor.id==='provider_setup'&&descriptor.url==='index.html?window=provider_setup','wrong native child');
 await pick(document.getElementById('provider-preset'),'OpenAI');assert(document.getElementById('provider-preset').dataset.value==='OpenAI'&&document.getElementById('provider-name').value==='OpenAI','first preset label/name missing');
 await pick(document.getElementById('provider-preset'),'Claude');assert(document.getElementById('provider-preset').dataset.value==='Claude'&&document.getElementById('provider-name').value==='Claude','switch preset label/name stale');assert(document.getElementById('provider-api-type').dataset.value==='anthropic','preset type missing');assert(document.getElementById('provider-url').value==='https://api.anthropic.com/v1','preset endpoint missing');await input('provider-key','discard-secret');await pick(document.getElementById('provider-api-type'),'gemini');assert(document.getElementById('provider-key').value==='','protocol endpoint switch leaked key');assert(document.getElementById('provider-preset').dataset.value==='','custom protocol retained stale preset');await input('provider-name','cancel me');document.getElementById('open').click();await pause(30);assert(document.getElementById('provider-name').value==='cancel me','reopen lost draft');button('取消').click();await wait(()=>!childVisible);assert(writes===1,'cancel persisted');
 await open();assert(document.getElementById('provider-name').value==='','reopen leaked old draft');submit();await wait(()=>document.querySelector('[role=alert]'));assert(writes===1,'empty form persisted');
 await input('provider-name','MainmodelAPI');await input('provider-url','http://localhost:1234/v1');submit();await pause(30);assert(document.querySelector('[role=alert]').textContent.includes('已存在'),'duplicate not blocked');
 await input('provider-name','New');await input('provider-url','javascript:alert(1)');submit();await pause(30);assert(writes===1,'invalid URL persisted');
 await pick(document.getElementById('provider-api-type'),'anthropic');assert(document.getElementById('provider-url').value==='javascript:alert(1)','protocol switch overwrote custom endpoint');await input('provider-url','http://localhost:1234/v1');await input('provider-key','fixture-secret');assert(document.getElementById('provider-key').type==='password','key exposed');
 button('显示').click();await pause(20);assert(document.getElementById('provider-key').type==='text','show key failed');button('隐藏').click();
 assert(!document.querySelector('input[type=number]')&&!document.querySelector('details'),'provider child still exposes model parameters');
 failWrite=true;submit();await wait(()=>document.querySelector('[role=alert]')?.textContent.includes('自动保存未完成'));assert(childVisible&&writes===1,'failed save closed or persisted');
 const failedId=lastRequest;failWrite=false;writeDelay=150;submit();await pause(20);await input('traveler','typed during save');await wait(()=>!childVisible);assert(lastRequest===failedId,'retry changed request ID');await wait(()=>saved.traveler.name==='typed during save');
 assert(saved.providers.New.api_type==='anthropic','API type not persisted');assert(saved.providers.New.api_key==='fixture-secret'&&saved.providers.New.max_tokens===2048,'provider not saved');assert(Object.keys(saved.providers).filter(n=>n==='New').length===1,'duplicate provider');assert(saved.providers.Backup.max_tokens===2000,'existing provider changed');
 writeDelay=0;await open();await input('provider-name','AckRetry');await input('provider-url','https://example.invalid/v1');dropAck=true;submit();await wait(()=>!!saved.providers.AckRetry);const before=writes;await pause(8100);assert(button('重试确认')&&!button('重试确认').disabled,'ack timeout not retryable');const ackId=lastRequest;dropAck=false;submit();await wait(()=>!childVisible);assert(lastRequest===ackId&&writes===before,'ack retry wrote twice');
 await open();window.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape'}));await wait(()=>!childVisible);assert(writes===before,'Escape saved');
 assert(localStorage.length===0,'secret stored in browser storage');
 await open();assert((await optionsOf(document.getElementById('provider-api-type'))).length===6,'protocols missing');document.querySelector('aside').style.display='none';
 const p=document.createElement('pre');p.id='evidence';p.textContent=JSON.stringify({passed:true,writes,opens,closed,submits,checks:['six selectable API types and presets','API type persisted with automatic save','custom endpoint retention and credential isolation','real provider form and parent bridge','automatic edit persistence','native descriptor','cancel and Escape','duplicate and URL validation; request parameters centralized','credential masking','failure retry','in-flight edits','lost acknowledgement idempotence','StrictMode lifecycle']});document.body.append(p);
})().catch(e=>{const p=document.createElement('pre');p.id='evidence';p.textContent=JSON.stringify({passed:false,error:String(e),notices,writes,submits,saveState:autosave.state});document.body.append(p);});

`);
let server;
const profile=mkdtempSync(join(tmpdir(),'elaina-provider-browser-'));
try {
 const out=join(fixture,'dist');await build({root:fixture,configFile:join(web,'vite.config.ts'),logLevel:'warn',build:{outDir:out,emptyOutDir:true,rollupOptions:{input:{index:join(fixture,'index.html')}}}});
 server=createServer((req,res)=>{const url=new URL(req.url,'http://localhost');if(url.pathname==='/settings.css'){res.setHeader('Content-Type','text/css');return res.end(css);}const file=resolve(out,'.'+(url.pathname==='/'?'/index.html':url.pathname));if(!file.startsWith(out+sep)||!existsSync(file)){res.writeHead(404);return res.end();}res.setHeader('Content-Type',file.endsWith('.js')?'application/javascript':file.endsWith('.css')?'text/css':'text/html');res.end(readFileSync(file));});
 await new Promise(r=>server.listen(0,'127.0.0.1',r));let output='',errors='';
 await new Promise((done,fail)=>{const child=spawn(browser,['--headless=new','--disable-gpu','--no-first-run','--disable-background-networking', '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1','--user-data-dir='+profile,'--virtual-time-budget=26000','--window-size=560,780',...(screenshot?['--screenshot='+screenshot]:[]),'--dump-dom',`http://127.0.0.1:${server.address().port}/`],{windowsHide:true,stdio:['ignore','pipe','pipe']});child.stdout.on('data',b=>output+=b);child.stderr.on('data',b=>errors+=b);child.on('error',fail);const timer=setTimeout(()=>{child.kill();fail(Error('browser timeout'));},45000);child.on('close',code=>{clearTimeout(timer);code===0?done():fail(Error('browser exit '+code));});});
 const match=output.match(/<pre id="evidence">([^<]+)<\/pre>/);if(!match)throw Error('No browser evidence: '+errors.slice(-1000));
 const result=JSON.parse(match[1].replaceAll('&amp;','&').replaceAll('&quot;','"').replaceAll('&gt;','>').replaceAll('&lt;','<'));console.log(JSON.stringify(result,null,2));if(!result.passed)throw Error(result.error);
} finally {
 if(server)await new Promise(r=>server.close(r));for(const p of [fixture,profile])try{rmSync(p,{recursive:true,force:true,maxRetries:5,retryDelay:100});}catch{}
}
