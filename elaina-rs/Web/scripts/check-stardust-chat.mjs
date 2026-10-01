import { readFileSync, readdirSync, writeFileSync, mkdtempSync, existsSync, rmSync } from "node:fs";
import { resolve, join, sep, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { build } from "vite";

// Execute the real App router, React controls, controller and command bus.
// Only native transport and its durable server records are deterministic.
const web = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "elaina-stardust-chat-"));
const profile = mkdtempSync(join(tmpdir(), "elaina-stardust-chat-browser-"));
const source = (file) => JSON.stringify(join(web, "src", file).replaceAll("\\", "/"));
const browser = process.env.ELAINA_TEST_BROWSER || (process.platform === "win32"
  ? join(process.env["ProgramFiles(x86)"], "Microsoft/Edge/Application/msedge.exe") : "chromium");
const assets = join(web, "dist/assets");
const cssName = readdirSync(assets).find((name) => name.endsWith(".css"));
if (!cssName) throw new Error("Build the production Web CSS before running the rendered chat test");
const css = readFileSync(join(assets, cssName));
writeFileSync(join(fixture, "index.html"), `<html><head><meta charset="utf-8"><link rel="stylesheet" href="/production.css"><script>
window.__ELAINA_WINDOW_ID__='platform';
window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'platform'},currentWebview:{label:'platform'}},invoke:async()=>{throw Error('unexpected early native call')},transformCallback:()=>1,unregisterCallback:()=>{}};
</script></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>`);
writeFileSync(join(fixture, "entry.tsx"), `
import React,{useState}from'react';import{createRoot}from'react-dom/client';
import App from ${source("App.tsx")};
import{modelCatalogSourceId}from ${source("Service/settings/modelCatalogState.ts")};
const copy=v=>structuredClone(v),assert=(v,m)=>{if(!v)throw Error(m)},pause=()=>new Promise(r=>setTimeout(r,20));
const wait=async(fn,message='condition timeout')=>{await pause();for(let i=0;i<180;i++){if(fn())return;await pause()}throw Error(message+' '+String(fn))};
const canonical=value=>JSON.stringify((function sort(v){return Array.isArray(v)?v.map(sort):v&&typeof v==='object'?Object.fromEntries(Object.keys(v).sort().map(k=>[k,sort(v[k])])):v})(value));
const connection=url=>({api_type:'openai_chat',base_url:url,api_key:'fixture-key',timeout_seconds:60,max_tokens:3000,temperature:0.5});
let saved={providers:{Alpha:connection('https://a.invalid/v1'),Beta:connection('https://b.invalid/v1'),Chapter:connection('https://chapter.invalid/v1')},
 companion:{session_id:'lumos.fixture',voice_thoughts:true},reason_primary:{provider:'Chapter',model:'lumos'},traveler:{name:'untouched'},
 stardust:{modelPrimary:{provider:'Chapter',model:'chapter'},modelBackup:null,persona:'chapter persona',voiceEnabled:false,
 director:{pace:'natural',initiative:'natural',narration:'light',perspective:'third_person',allowUserActions:false},
 maxBeats:4,speechLookahead:2,worldBookMaxEntries:6,worldBookMaxChars:1800,styleExampleMax:2,cardImportEnabled:true,
 promptPresets:{enabled:true,selectedPresetId:'chapter',preferCharacterPrompts:true,presets:[{id:'chapter',name:'chapter',mainPrompt:'chapter main',postHistoryInstructions:'chapter post'}]},
 workbench:{future:'preserved',chat:{defaultModels:[{provider:'Alpha',model:'a',thinking_mode:'disabled',streaming_tools:true},{provider:'Beta',model:'b'}],systemPrompt:'ordinary chat prompt',maxContextMessages:40,future:'chat additive'},translation:{defaultModels:[{provider:'Beta',model:'translate'}],sourceLanguage:'auto',targetLanguage:'zh',future:'translation additive'}}}};
const unrelated=copy({companion:saved.companion,reason_primary:saved.reason_primary,traveler:saved.traveler,chapter:{modelPrimary:saved.stardust.modelPrimary,persona:saved.stardust.persona,promptPresets:saved.stardust.promptPresets}});
const records=new Map(),commands=[],callbacks=new Map(),listeners=new Map();let serial=0,nextId=0,clock=0,closeCalls=0;
let acceptedRelease,holdAccepted=false,heldRead,holdRead=false,heldList,holdList=false,failRename=false,failDelete=false,failSend=false,malformedAccepted=false;
const stamp=()=>new Date(Date.UTC(2026,9,2,0,0,++clock)).toISOString();
const active=r=>r.status==='queued'||r.status==='running';
const summary=t=>({id:t.id,purpose:t.purpose,title:t.title,revision:t.revision,createdAt:t.createdAt,updatedAt:t.updatedAt,exchangeCount:t.exchanges.length,activeResponses:t.exchanges.flatMap(e=>e.responses).filter(active).length});
const latest=t=>t.exchanges[t.exchanges.length-1];
const entry=async(config,models)=>({host:new URL(config.base_url).host,endpoint:config.base_url,source_id:await modelCatalogSourceId(config),status:'ok',models:models.map(id=>({id,source:'live',capabilities:['capability.text_generation'],confidence:'declared'}))});
window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:(_event,id)=>listeners.delete(id)};
window.__TAURI_INTERNALS__.transformCallback=fn=>{const id=++nextId;callbacks.set(id,fn);return id};
window.__TAURI_INTERNALS__.unregisterCallback=id=>callbacks.delete(id);
window.__TAURI_INTERNALS__.invoke=async(name,args)=>{
 if(name==='plugin:event|listen'){const id=++nextId;listeners.set(id,args);return id}
 if(name==='plugin:event|unlisten'){listeners.delete(args.eventId);return}
 if(name==='plugin:window|close'||name==='plugin:window|destroy'){closeCalls++;return}
 assert(name==='dispatch_app_command','unexpected native call '+name);
 const c=args.command,p=c.payload,ok=payload=>({ok:true,payload}),fail=message=>({ok:false,error:{message}});
 assert(c.source==='ui.frontend'&&c.target==='runtime.elaina'&&['settings_read','settings_write'].includes(c.kind),'workbench owner route');commands.push(copy(c));
 if(p.scope==='runtime_config')return ok(copy(saved));
 if(p.scope==='stardust_resources'||p.scope==='stardust_knowledgebases')return ok([]);
 if(p.scope==='model_catalog')return ok({version:1,providers:{Alpha:await entry(saved.providers.Alpha,['a','c']),Beta:await entry(saved.providers.Beta,['b','translate','d']),Chapter:await entry(saved.providers.Chapter,['chapter','lumos'])}});
 if(p.scope==='dialogue_history')return ok([]);
 if(p.scope==='stardust_chat_threads'){
  const snapshot=Array.from(records.values()).filter(t=>!p.purpose||t.purpose===p.purpose).map(summary).sort((a,b)=>b.updatedAt.localeCompare(a.updatedAt));
  if(holdList){holdList=false;return await new Promise(resolve=>heldList=()=>resolve(fail('obsolete list failure')))}return ok(copy(snapshot));
 }
 if(p.scope==='stardust_chat_thread'){
  const snapshot=copy(records.get(p.thread_id));assert(snapshot,'missing thread read');
  if(holdRead){holdRead=false;return await new Promise(resolve=>heldRead=(failure=false)=>resolve(failure?fail('obsolete thread failure'):ok(snapshot)))}return ok(snapshot);
 }
 if(p.action==='save_stardust_config'){
  assert(canonical(p.expected_stardust)===canonical(saved.stardust),'missing Stardust CAS');saved.stardust=copy(p.stardust);return ok({success:true,stardust:copy(saved.stardust)});
 }
 if(p.action==='stardust_chat_create'){
  assert(!Object.hasOwn(p,'settings'),'new UI thread should capture fresh server defaults');const defaults=saved.stardust.workbench;
  const id='thread.'+(++serial),time=stamp(),t={id,purpose:p.purpose,title:p.title,settings:{models:copy(p.purpose==='chat'?defaults.chat.defaultModels:defaults.translation.defaultModels).map(({streaming_tools,...route})=>route),systemPrompt:p.purpose==='chat'?defaults.chat.systemPrompt:'',maxContextMessages:defaults.chat.maxContextMessages,sourceLanguage:defaults.translation.sourceLanguage,targetLanguage:defaults.translation.targetLanguage},revision:1,createdAt:time,updatedAt:time,exchanges:[]};
  records.set(id,t);return ok(copy(t));
 }
 const t=records.get(p.thread_id);
 if(p.action==='stardust_chat_rename'){
  if(failRename){failRename=false;return fail('rename failed')}t.title=p.title;t.revision++;t.updatedAt=stamp();return ok(copy(t));
 }
 if(p.action==='stardust_chat_delete'){
  if(failDelete){failDelete=false;return ok({success:true,deleted:false})}return ok({success:true,deleted:records.delete(p.thread_id)});
 }
 if(p.action==='stardust_chat_send'){
  if(failSend){failSend=false;return fail('provider dispatch failed')}
  assert(p.models.length>=1&&p.models.length<=4&&!p.models.some(r=>Object.hasOwn(r,'streaming_tools')),'explicit bounded text-only choices');
  const last=latest(t);assert(!t.exchanges.some(e=>e.responses.some(active)),'overlapping send');
  if(last&&last.responses.length>1&&last.responses.some(r=>r.status==='completed')&&!last.selectedResponseId&&!p.parent_response_id)return fail('select a response first');
  const e={id:'exchange.'+(++serial),input:p.input,parentResponseId:p.parent_response_id??null,contextSnapshot:{resources:[],collections:[],excerpts:[]},languages:p.languages?copy(p.languages):null,responses:p.models.map(route=>({id:'response.'+(++serial),route:copy(route),status:'queued',text:'',seq:0})),selectedResponseId:null,createdAt:stamp()};
  t.exchanges.push(e);t.revision++;t.updatedAt=stamp();
  const accepted={threadId:t.id,exchangeId:e.id,responseIds:e.responses.map(r=>r.id),revision:t.revision,thread:copy(t)};
  if(malformedAccepted){malformedAccepted=false;accepted.responseIds.push(accepted.responseIds[0])}
  if(holdAccepted){holdAccepted=false;return await new Promise(resolve=>acceptedRelease=()=>resolve(ok(accepted)))}return ok(accepted);
 }
 if(p.action==='stardust_chat_select_response'){
  const e=t.exchanges.find(e=>e.id===p.exchange_id),r=e.responses.find(r=>r.id===p.response_id);assert(r.status==='completed','select incomplete response');e.selectedResponseId=r.id;t.revision++;t.updatedAt=stamp();return ok(copy(t));
 }
 if(p.action==='stardust_chat_cancel'){
  const e=t.exchanges.find(e=>e.id===p.exchange_id);for(const r of e.responses)if(active(r)&&(!p.response_id||r.id===p.response_id)){r.status='cancelled';r.seq++;}t.revision++;t.updatedAt=stamp();return ok(copy(t));
 }
 throw Error('unexpected protocol '+JSON.stringify(p));
};
const emit=async(event,payload)=>{for(const[id,args]of Array.from(listeners))if(args.event===event)await callbacks.get(args.handler)?.({event,id,payload})};
const envelope=(t,e,r,status,text,seq,revision)=>({id:'event.'+(++serial),source:'service.stardust.chat',target:'ui.frontend',correlation_id:e.id,status:status==='completed'?'finished':status==='failed'?'failed':status==='cancelled'?'cancelled':'delta',payload:{owner:'stardust',workspace:t.purpose,event:status==='completed'?'chat_response_finished':status==='failed'?'chat_response_failed':status==='cancelled'?'chat_response_cancelled':'chat_response_delta',thread_id:t.id,exchange_id:e.id,response_id:r.id,provider:r.route.provider,model:r.route.model,text,status,seq,revision}});
const advance=async(t,e,r,status,text,seq=r.seq+1,revision=t.revision+1)=>{r.status=status;r.text=text;r.seq=seq;t.revision=Math.max(t.revision,revision);t.updatedAt=stamp();if(status==='failed')r.error='partial provider failure';if(status==='completed'&&e.responses.length===1)e.selectedResponseId=r.id;const event=envelope(t,e,r,status,text,seq,revision);if(r.error)event.payload.error=r.error;await emit('object-event',event)};
function Fixture(){const[key,setKey]=useState(0);window.remountWorkbench=()=>setKey(k=>k+1);return <App key={key}/>}
createRoot(document.getElementById('root')).render(<Fixture/>);
const nav=id=>document.querySelector('[data-stardust-navigation="'+id+'"]'),close=()=>document.querySelector('[data-conversation-navigation="close"]');
const field=label=>document.querySelector('[aria-label="'+label+'"]');
const btn=(text,root=document)=>Array.from(root.querySelectorAll('button')).find(b=>b.textContent.trim()===text);
const input=async(label,value)=>{const e=field(label);assert(e,'missing '+label);const type=e.tagName==='TEXTAREA'?HTMLTextAreaElement:HTMLInputElement;Object.getOwnPropertyDescriptor(type.prototype,'value').set.call(e,value);e.dispatchEvent(new Event('input',{bubbles:true}));await pause()};
const choose=async(name,value)=>{const e=document.querySelector('select[name="'+name+'"]');assert(e,'missing model '+name);e.value=JSON.stringify(value);e.dispatchEvent(new Event('change',{bubbles:true}));await pause()};
const chooseLanguage=async(label,value)=>{const e=field(label);assert(e,'missing language '+label);e.value=value;e.dispatchEvent(new Event('change',{bubbles:true}));await pause()};
const card=id=>document.querySelector('[data-stardust-response-id="'+id+'"]');
const threadButton=id=>document.querySelector('[data-stardust-thread-id="'+id+'"]');
const sendCalls=()=>commands.filter(c=>c.payload.action==='stardust_chat_send');
const cancelCalls=()=>commands.filter(c=>c.payload.action==='stardust_chat_cancel');
const checks=[];let layout;
(async()=>{
 await wait(()=>nav('chat'),'real App router');nav('chat').click();await wait(()=>btn('创建对话')&&!btn('创建对话').disabled);
 btn('新对话').click();await wait(()=>field('聊天消息'));
 const first=Array.from(records.values())[0];assert(first.settings.models[0].model==='a'&&first.settings.systemPrompt==='ordinary chat prompt','chat inherited chapter defaults');
 assert(first.settings.models.length===2&&first.settings.models[0].thinking_mode==='disabled','captured chat choices');
 document.querySelector('[data-stardust-request-options]').open=true;
 await input('聊天消息','  raw input\\n保留空格  ');holdAccepted=true;btn('发送').click();await wait(()=>acceptedRelease);
 const firstExchange=latest(first),[a,b]=firstExchange.responses;assert(firstExchange.input==='  raw input\\n保留空格  ','literal input truncated');
 await advance(first,firstExchange,a,'running','before acceptance');acceptedRelease();acceptedRelease=null;
 await wait(()=>card(a.id)?.textContent.includes('before acceptance'),'pre-ack delta lost');assert(field('聊天消息').value==='','accepted input did not clear');
 const frame=document.querySelector('[data-stardust-frame]').getBoundingClientRect(),left=card(a.id).getBoundingClientRect(),right=card(b.id).getBoundingClientRect(),composer=field('聊天消息').getBoundingClientRect();
 layout={frameWidth:frame.width,answerWidth:left.width,columns:Math.abs(left.top-right.top)<1&&left.right<=right.left,composerBottom:composer.bottom};
 assert(layout.columns&&left.left>=frame.left&&right.right<=frame.right&&composer.bottom<=frame.bottom,'comparison or composer exceeds rendered workspace');
 assert(getComputedStyle(card(a.id).querySelector('.whitespace-pre-wrap')).whiteSpace==='pre-wrap','answer text loses line breaks');
 assert(sendCalls()[0].payload.models[0].thinking_mode==='disabled'&&!Object.hasOwn(sendCalls()[0].payload.models[0],'streaming_tools'),'tools or thinking route drift');
 await advance(first,firstExchange,b,'running','B newer revision',1,10);await advance(first,firstExchange,a,'running','A independently later seq',2,9);
 await wait(()=>card(a.id).textContent.includes('A independently later seq')&&card(b.id).textContent.includes('B newer revision'),'cross-model revision suppressed text');
 for(const mutate of [e=>e.source='engine.dialogue',e=>e.target='ui.other',e=>e.payload.owner='lumos',e=>e.payload.workspace='translation',e=>e.correlation_id='wrong',e=>e.payload.thread_id='other',e=>e.payload.exchange_id='wrong',e=>e.payload.response_id='wrong',e=>e.payload.provider='Chapter',e=>e.payload.model='chapter',e=>e.status='finished']){const bad=envelope(first,firstExchange,a,'running','UNTRUSTED',99,99);mutate(bad);await emit('object-event',bad)}
 await pause();assert(!document.querySelector('[data-stardust-chat-workspace]').textContent.includes('UNTRUSTED'),'foreign event contaminated chat');
 await advance(first,firstExchange,a,'completed','answer A',3,11);await advance(first,firstExchange,b,'failed','partial B',2,12);
 await wait(()=>card(a.id)?.dataset.responseStatus==='completed'&&card(b.id)?.dataset.responseStatus==='failed');
 await input('聊天消息','continue exact');assert(btn('发送').disabled,'comparison continued without selection');
 assert(card(b.id).textContent.includes('partial B')&&card(b.id).textContent.includes('partial provider failure'),'partial failure missing');
 btn('选择此回答',card(a.id)).click();await wait(()=>firstExchange.selectedResponseId===a.id&&!btn('发送').disabled);
 btn('发送').click();await wait(()=>first.exchanges.length===2&&!field('聊天消息').disabled);const secondExchange=latest(first),[a2,b2]=secondExchange.responses;
 assert(sendCalls()[1].payload.parent_response_id===a.id,'selected ancestry missing');
 await advance(first,secondExchange,a2,'running','stop partial A');await advance(first,secondExchange,b2,'running','stop partial B');
 btn('停止此回答',card(a2.id)).click();await wait(()=>card(a2.id)?.dataset.responseStatus==='cancelled');
 assert(card(b2.id).dataset.responseStatus==='running'&&cancelCalls()[0].payload.response_id===a2.id,'individual stop cancelled sibling');
 await emit('object-event',envelope(first,secondExchange,a2,'running','revived cancelled',99,99));await pause();assert(card(a2.id).dataset.responseStatus==='cancelled'&&!card(a2.id).textContent.includes('revived'),'late event revived cancellation');
 btn('停止全部').click();await wait(()=>card(b2.id)?.dataset.responseStatus==='cancelled'&&btn('发送'));
 assert(!Object.hasOwn(cancelCalls()[1].payload,'response_id'),'all-stop sent one-response target');
 await input('聊天消息','retry after cancellation');btn('发送').click();await wait(()=>first.exchanges.length===3&&!field('聊天消息').disabled);
 assert(sendCalls()[2].payload.parent_response_id===a.id,'failed-only retry lost prior selected ancestry');
 const retry=latest(first);await advance(first,retry,retry.responses[0],'completed','retry A');await advance(first,retry,retry.responses[1],'completed','retry B');
 await wait(()=>card(retry.responses[1].id)?.dataset.responseStatus==='completed');btn('选择此回答',card(retry.responses[1].id)).click();await wait(()=>retry.selectedResponseId===retry.responses[1].id);
 checks.push('verbatim input and explicit independent model choices','pre-ack and per-response streaming sequence merge','owner/thread/exchange/response/provider event fences','comparison selection and exact continuation ancestry','partial errors, individual/all stop and failed-only retry');

 // The server keeps jobs across workspace and window lifetimes; old UI replies
 // must not clear a newly mounted composer or cancel a background request.
 await input('聊天消息','background job');holdAccepted=true;btn('发送').click();await wait(()=>acceptedRelease);const background=latest(first);
 const cancelsBefore=cancelCalls().length,sendsBeforeReopen=sendCalls().length;nav('translation').click();await wait(()=>document.querySelector('[data-stardust-chat-workspace="translation"]'));
 nav('chat').click();await wait(()=>field('聊天消息')&&!field('聊天消息').disabled);await input('聊天消息','new mount draft');
 acceptedRelease();acceptedRelease=null;await pause();await pause();assert(field('聊天消息').value==='new mount draft','old accepted reply cleared new mount draft');
 close().click();await wait(()=>closeCalls===1);assert(cancelCalls().length===cancelsBefore,'close cancelled durable chat job');
 window.remountWorkbench();await wait(()=>nav('chat'));nav('chat').click();await wait(()=>card(background.responses[0].id));
 await advance(first,background,background.responses[0],'running','recover partial');await advance(first,background,background.responses[1],'running','recover second');
 // A backend restart explicitly marks unfinished work interrupted, preserving text.
 for(const r of background.responses){r.status='interrupted';r.seq++}first.revision++;first.updatedAt=stamp();
 window.remountWorkbench();await wait(()=>nav('chat'));nav('chat').click();await wait(()=>card(background.responses[0].id)?.dataset.responseStatus==='interrupted');
 assert(card(background.responses[0].id).textContent.includes('recover partial')&&btn('发送'),'interrupted recovery discarded partial or locked composer');assert(sendCalls().length===sendsBeforeReopen,'remount replayed a provider request');

 // Superseded reads, including failures, cannot overwrite a fresh selected thread.
 holdRead=true;holdList=true;btn('重新读取').click();await wait(()=>heldRead&&heldList);btn('重新读取').click();await pause();await pause();heldRead(true);heldRead=null;heldList();heldList=null;
 await pause();await pause();assert(!document.body.textContent.includes('obsolete thread failure')&&!document.body.textContent.includes('obsolete list failure'),'superseded read error shown');
 btn('新对话').click();await wait(()=>records.size===2&&field('聊天消息')&&!field('聊天消息').disabled);const second=Array.from(records.values())[1];
 holdRead=true;threadButton(first.id).click();await wait(()=>heldRead);threadButton(second.id).click();await wait(()=>threadButton(second.id)?.getAttribute('aria-current')==='page');heldRead();heldRead=null;await pause();assert(threadButton(second.id).getAttribute('aria-current')==='page','late thread read selected old thread');
 btn('重命名').click();await wait(()=>field('会话名称'));await input('会话名称','renamed ordinary');failRename=true;btn('保存名称').click();await wait(()=>document.body.textContent.includes('rename failed'));assert(field('会话名称').value==='renamed ordinary','rename failure lost draft');
 btn('保存名称').click();await wait(()=>second.title==='renamed ordinary'&&!field('会话名称'));
 btn('删除会话').click();await wait(()=>btn('确认删除'));failDelete=true;btn('确认删除').click();await wait(()=>document.body.textContent.includes('会话未删除'));assert(threadButton(second.id),'false deletion removed thread locally');
 btn('确认删除').click();await wait(()=>!records.has(second.id)&&!threadButton(second.id));
 checks.push('workspace/window background jobs and old-mount acknowledgement fence','interrupted readback retains partial text without replay','stale read success/error fences','rename failure retry and delete acknowledgement');

 nav('settings').click();await wait(()=>field('聊天系统提示词'));
 await input('聊天系统提示词','new independent chat prompt');await input('上下文消息数','12');await chooseLanguage('默认源语言','en');await chooseLanguage('默认目标语言','ja');
 btn('保存全部默认设置').click();await wait(()=>saved.stardust.workbench.chat.systemPrompt==='new independent chat prompt'&&!close().disabled);
 assert(saved.stardust.workbench.chat.maxContextMessages===12&&saved.stardust.workbench.translation.targetLanguage==='ja','independent defaults not persisted');
 assert(saved.stardust.workbench.future==='preserved'&&saved.stardust.workbench.chat.future==='chat additive'&&saved.stardust.workbench.translation.future==='translation additive','additive workbench fields lost');
 assert(canonical(unrelated)===canonical({companion:saved.companion,reason_primary:saved.reason_primary,traveler:saved.traveler,chapter:{modelPrimary:saved.stardust.modelPrimary,persona:saved.stardust.persona,promptPresets:saved.stardust.promptPresets}}),'chapter/Lumos owner changed');
 nav('chat').click();await wait(()=>field('聊天消息'));assert(first.settings.systemPrompt==='ordinary chat prompt','global save mutated existing captured defaults');
 btn('新对话').click();await wait(()=>records.size===2);const fresh=Array.from(records.values()).find(t=>t.id!==first.id);await wait(()=>threadButton(fresh.id)?.getAttribute('aria-current')==='page');
 assert(fresh.settings.systemPrompt==='new independent chat prompt'&&fresh.settings.maxContextMessages===12,'new thread did not capture saved defaults');
 document.querySelector('[data-stardust-request-options]').open=true;
 const picker=document.querySelector('[data-stardust-model-set="stardust-chat-model"]');btn('添加模型',picker).click();await pause();btn('添加模型',picker).click();await pause();assert(btn('添加模型',picker).disabled,'more than four choices permitted');
 await choose('stardust-chat-model-2',['Alpha','c']);await choose('stardust-chat-model-3',['Beta','d']);
 await input('聊天消息','four routes');btn('发送').click();await wait(()=>fresh.exchanges.length===1&&!field('聊天消息').disabled);assert(latest(fresh).responses.length===4,'four-model request not represented');btn('停止全部').click();await wait(()=>latest(fresh).responses.every(r=>r.status==='cancelled'));
 // Empty choices stay empty rather than silently using the chapter route.
 for(let i=0;i<4;i++){picker.querySelector('[aria-label="移除模型 1"]').click();await pause()}
 await input('聊天消息','no implicit route');const sendsBefore=sendCalls().length;btn('发送').click();await wait(()=>document.body.textContent.includes('请选择 1–4 个模型'));assert(sendCalls().length===sendsBefore&&field('聊天消息').value==='no implicit route','empty choices used hidden fallback or discarded draft');
 btn('添加模型',picker).click();await pause();await choose('stardust-chat-model-0',['Alpha','a']);failSend=true;btn('发送').click();await wait(()=>document.body.textContent.includes('provider dispatch failed'));assert(field('聊天消息').value==='no implicit route','send failure lost draft');
 malformedAccepted=true;btn('发送').click();await wait(()=>document.body.textContent.includes('响应标识不匹配'));assert(field('聊天消息').value==='no implicit route','malformed ack cleared draft');btn('重新读取').click();await wait(()=>card(latest(fresh).responses[0].id));btn('停止全部').click();await wait(()=>latest(fresh).responses.every(r=>r.status==='cancelled'));
 checks.push('independent defaults CAS, captured new/existing settings and owner preservation','four-model controls and empty-choice rejection','failed send and malformed acknowledgement preserve draft');

 nav('translation').click();await wait(()=>btn('创建翻译记录'));btn('新翻译').click();await wait(()=>field('翻译原文'));
 const translation=Array.from(records.values()).find(t=>t.purpose==='translation');assert(translation.settings.models.length===1&&translation.settings.models[0].model==='translate'&&translation.settings.systemPrompt==='','translation inherited chat/chapter prompt or model');
 document.querySelector('[data-stardust-request-options]').open=true;await chooseLanguage('源语言','en');await chooseLanguage('目标语言','ja');
 await input('翻译原文','  Hello\\nWorld  ');btn('翻译').click();await wait(()=>translation.exchanges.length===1&&!field('翻译原文').disabled);
 const translated=latest(translation),send=sendCalls()[sendCalls().length-1].payload;assert(send.input==='  Hello\\nWorld  '&&send.models[0].model==='translate'&&send.languages.sourceLanguage==='en'&&send.languages.targetLanguage==='ja','translation wire changed original or languages');
 await advance(translation,translated,translated.responses[0],'completed','こんにちは\\n世界');await wait(()=>card(translated.responses[0].id)?.textContent.includes('こんにちは'));
 assert(document.querySelector('[data-stardust-exchange-id="'+translated.id+'"]').textContent.includes('英语 → 日语'),'translation exchange language record missing');
 window.remountWorkbench();await wait(()=>nav('translation'));nav('translation').click();await wait(()=>card(translated.responses[0].id)?.dataset.responseStatus==='completed');assert(field('目标语言').value==='ja'&&field('源语言').value==='en','translation language readback lost');
 assert(commands.every(c=>!c.payload.action||c.payload.action.startsWith('stardust_chat_')||c.payload.action==='save_stardust_config'),'unrelated owner mutation');
 checks.push('translation raw text, independent model/prompt, languages and persisted result');
 const evidence=document.createElement('pre');evidence.id='evidence';evidence.textContent=JSON.stringify({passed:true,threadCount:records.size,sends:sendCalls().length,cancels:cancelCalls().length,layout,checks});document.body.append(evidence);
})().catch(error=>{const evidence=document.createElement('pre');evidence.id='evidence';evidence.textContent=JSON.stringify({passed:false,error:String(error),workspace:document.querySelector('[data-stardust-workspace]')?.dataset.stardustWorkspace,status:document.querySelector('[data-stardust-chat-workspace] [role="status"]')?.textContent,checks});document.body.append(evidence)});
`);
let server;
try {
  const out = join(fixture, "dist");
  await build({ root: fixture, configFile: join(web, "vite.config.ts"), logLevel: "warn",
    build: { outDir: out, emptyOutDir: true, rollupOptions: { input: { index: join(fixture, "index.html") } } } });
  server = createServer((req, res) => {
    const url = new URL(req.url, "http://localhost");
    if (url.pathname === "/production.css") { res.setHeader("Content-Type", "text/css"); return res.end(css); }
    const file = resolve(out, "." + (url.pathname === "/" ? "/index.html" : url.pathname));
    if (!file.startsWith(out + sep) || !existsSync(file)) { res.writeHead(404); return res.end(); }
    res.setHeader("Content-Type", file.endsWith(".js") ? "application/javascript" : file.endsWith(".css") ? "text/css" : "text/html");
    res.end(readFileSync(file));
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  let output = "", errors = "";
  await new Promise((done, fail) => {
    const child = spawn(browser, ["--headless=new", "--disable-gpu", "--no-first-run", "--disable-background-networking", "--user-data-dir=" + profile,
      "--virtual-time-budget=24000", "--window-size=1280,1000", "--dump-dom", `http://127.0.0.1:${server.address().port}/`], { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] });
    child.stdout.on("data", (bytes) => output += bytes); child.stderr.on("data", (bytes) => errors += bytes);
    child.on("error", fail);
    const timer = setTimeout(() => { child.kill(); fail(new Error("Rendered chat browser timeout")); }, 45000);
    child.on("close", (code) => { clearTimeout(timer); code === 0 ? done() : fail(new Error(`Browser exit ${code}`)); });
  });
  const match = output.match(/<pre id="evidence">([^<]+)<\/pre>/);
  if (!match) throw new Error("No rendered chat evidence: " + errors.slice(-1200));
  const result = JSON.parse(match[1].replaceAll("&amp;", "&").replaceAll("&quot;", '"').replaceAll("&gt;", ">").replaceAll("&lt;", "<"));
  console.log(JSON.stringify({ ...result, productionCss: cssName }, null, 2));
  if (!result.passed) throw new Error(result.error);
} finally {
  if (server) await new Promise((done) => server.close(done));
  for (const dir of [fixture, profile]) try { rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 }); } catch {}
}
