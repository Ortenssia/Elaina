import { readFileSync, readdirSync, writeFileSync, mkdtempSync, existsSync, rmSync } from "node:fs";
import { resolve, join, sep, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";
import { createServer } from "node:http";
import { launchTestBrowser } from "./lib/playwright-browser.mjs";
import { build } from "vite";

// Execute the real App router, React controls, controller and command bus.
// Only native transport and its durable server records are deterministic.
const web = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "elaina-stardust-chat-"));
const source = (file) => JSON.stringify(join(web, "src", file).replaceAll("\\", "/"));
const assets = join(web, "dist/assets");
const cssName = readFileSync(join(web, "dist/index.html"), "utf8").match(/<link[^>]+href="\/assets\/([^"/]+\.css)"/)?.[1];
if (!cssName) throw new Error("Build the production Web CSS before running the rendered chat test");
const cssNames = [cssName, ...readdirSync(assets).filter((name) => name.endsWith(".css") && name !== cssName).sort()];
const css = cssNames.map((name) => readFileSync(join(assets, name), "utf8")).join("\n");
writeFileSync(join(fixture, "index.html"), `<html><head><meta charset="utf-8"><link rel="stylesheet" href="/production.css"><script>
window.__ELAINA_WINDOW_ID__='platform';
window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'platform'},currentWebview:{label:'platform'}},invoke:async()=>{throw Error('unexpected early native call')},transformCallback:()=>1,unregisterCallback:()=>{}};
</script></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>`);
writeFileSync(join(fixture, "entry.tsx"), `
import React,{useState}from'react';import{createRoot}from'react-dom/client';
import App from ${source("App.tsx")};
import{modelCatalogSourceId}from ${source("Service/settings/modelCatalogState.ts")};
import{activeStardustChatPath,stardustChatContinuation}from ${source("Service/stardustChatTypes.ts")};
const copy=v=>structuredClone(v),assert=(v,m)=>{if(!v)throw Error(m)},pause=()=>new Promise(r=>setTimeout(r,20));
const wait=async(fn,message='condition timeout')=>{await pause();for(let i=0;i<180;i++){if(fn())return;await pause()}throw Error(message+' '+String(fn))};
const selectTrigger=target=>typeof target==='string'?Array.from(document.querySelectorAll('[data-name="'+target+'"],[role="combobox"][aria-label="'+target+'"]')).find(e=>!e.closest('[hidden]'))??null:target;
const optionsOf=async target=>{const t=selectTrigger(target);if(!t||t.disabled)return[];if(t.dataset.state!=='open'){t.click();await pause()}const list=Array.from(document.querySelectorAll('[role="option"]')).map(o=>({value:o.dataset.value,disabled:o.hasAttribute('data-disabled'),text:o.textContent,textContent:o.textContent}));(document.activeElement??document.body).dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await pause();return list};
const waitOptions=async(target,test,message='option condition timeout')=>{for(let i=0;i<90;i++){if(test(await optionsOf(target)))return;await pause()}throw Error(message+' '+String(test))};
const pick=async(target,value)=>{const t=selectTrigger(target);if(!t)throw Error('missing select '+target);if(t.dataset.state!=='open')t.click();let option;for(let i=0;i<90&&!option;i++){await pause();option=Array.from(document.querySelectorAll('[role="option"]')).find(o=>o.dataset.value===value)}if(!option)throw Error('missing option '+value+' in '+target);option.click();await pause()};
const isChecked=e=>e?.getAttribute('aria-checked')==='true';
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
const records=new Map(),commands=[],callbacks=new Map(),listeners=new Map(),exports=[],downloads=[];
let exportMode='saved',exportRelease,holdExport=false,workspaceRelease,holdWorkspace=false,directoryMode='selected';
const exportBytes=topic=>new TextEncoder().encode('authoritative original\\n'+JSON.stringify(topic));
const base64=bytes=>btoa(String.fromCharCode(...bytes));
const NativeBlob=Blob;window.Blob=class extends NativeBlob{constructor(parts=[],options){super(parts,options);this.fixtureBytes=parts.length===1&&parts[0] instanceof Uint8Array?parts[0]:null}};const blobs=new Map();let blobSerial=0;URL.createObjectURL=blob=>{const id='blob:fixture-chat-'+(++blobSerial);blobs.set(id,blob);return id};URL.revokeObjectURL=url=>blobs.delete(url);
const anchorClick=HTMLAnchorElement.prototype.click;HTMLAnchorElement.prototype.click=function(){if(this.download){downloads.push({filename:this.download,blob:blobs.get(this.href)});return}return anchorClick.call(this)};
const display={renderMode:'markdown',fontSize:16,fontFamily:'system',lineHeight:1.7,contentWidth:'comfortable',mathEnabled:true,codeHighlight:true,codeWrap:false,codeLineNumbers:false};
const chatCatalog=()=>saved.stardust.workbench.chatWorkspaces??{revision:1,selectedId:'default',assistants:[{id:'default',name:'默认聊天工作区',revision:1,settings:{models:copy(saved.stardust.workbench.chat.defaultModels).map(({streaming_tools,...route})=>route),systemPrompt:saved.stardust.workbench.chat.systemPrompt,maxContextMessages:saved.stardust.workbench.chat.maxContextMessages,sourceLanguage:saved.stardust.workbench.translation.sourceLanguage,targetLanguage:saved.stardust.workbench.translation.targetLanguage},display:copy(display),outputDirectory:null}]};saved.stardust.workbench.chatWorkspaces=copy(chatCatalog());let serial=0,nextId=0,clock=0,closeCalls=0;
const toolCatalog=[{id:'capability.stardust_time',name:'Time',description:'Read the current local time.',source:'builtin',requiresApproval:false},{id:'capability.stardust_web_search',name:'Web search',description:'Search.',source:'builtin',requiresApproval:false},{id:'capability.hub_list_tasks',name:'列出编码任务',description:'List tasks.',source:'hub',requiresApproval:false},{id:'capability.hub_create_task',name:'新建编码任务',description:'Create a task.',source:'hub',requiresApproval:true},{id:'capability.plugin.echo.run',name:'Echo',description:'Echo the given text.',source:'plugin',requiresApproval:true},{id:'capability.mcp.files.read',name:'Read file',description:'Read a file.',source:'mcp',serverName:'Files',requiresApproval:true}];
const conductorPreset={id:'conductor',name:'编码指挥',description:'Dispatch coding work.',systemPrompt:'CONDUCTOR PROMPT',tools:['capability.hub_list_tasks','capability.hub_create_task'],maxToolCalls:16};
const toolGrants=new Map([['default',[{tool:'capability.plugin.echo.run',grantedAt:'2026-10-06T00:00:00Z'}]]]),decisions=[];
let acceptedRelease,holdAccepted=false,heldRead,holdRead=false,heldList,holdList=false,failRename=false,failDelete=false,failSend=false,malformedAccepted=false,wrongWorkspaceAccepted=false;
// One send carries cited excerpts; their source can be made unreadable.
let citeNext=false,contentFails=false;
const ALPHA_TEXT='line one\\nline two\\nline three cited\\nline four cited\\nline five\\nline six\\nline seven\\nline eight';
const citedExcerpt=(citationId,id,displayName,lineStart,lineEnd,text)=>({citationId,source:{id,revision:2},displayName,text,contentHash:'h'.repeat(64),page:null,collectionId:null,collectionRevision:null,lineStart,lineEnd});
const stamp=()=>new Date(Date.UTC(2026,9,2,0,0,++clock)).toISOString();
const active=r=>r.status==='queued'||r.status==='running';
const summary=t=>({id:t.id,assistantId:t.assistantId,purpose:t.purpose,title:t.title,revision:t.revision,createdAt:t.createdAt,updatedAt:t.updatedAt,pinnedPosition:t.pinnedPosition,openedAt:t.openedAt,exchangeCount:t.exchanges.length,activeResponses:t.exchanges.flatMap(e=>e.responses).filter(active).length});
const listing=purpose=>Array.from(records.values()).filter(t=>!purpose||t.purpose===purpose).map(summary).sort((a,b)=>(a.pinnedPosition==null)-(b.pinnedPosition==null)||(a.pinnedPosition??0)-(b.pinnedPosition??0)||b.updatedAt.localeCompare(a.updatedAt)||a.id.localeCompare(b.id));
const latest=t=>t.exchanges[t.exchanges.length-1];
const owning=(t,id)=>{for(const e of t.exchanges){const r=e.responses.find(r=>r.id===id);if(r)return[e,r]}return[]};
// Like the repository: the touched exchange and its ancestry become the active path.
const activate=(t,id)=>{let e=t.exchanges.find(x=>x.id===id);while(e.parentResponseId){const[o,r]=owning(t,e.parentResponseId);r.selectedExchangeId=e.id;o.selectedResponseId=r.id;e=o}t.selectedRootId=e.id};
const entry=async(config,models)=>({host:new URL(config.base_url).host,endpoint:config.base_url,source_id:await modelCatalogSourceId(config),status:'ok',models:models.map(id=>({id,source:'live',capabilities:['capability.text_generation'],confidence:'declared'}))});
window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:(_event,id)=>listeners.delete(id)};
window.__TAURI_INTERNALS__.transformCallback=fn=>{const id=++nextId;callbacks.set(id,fn);return id};
window.__TAURI_INTERNALS__.unregisterCallback=id=>callbacks.delete(id);
window.__TAURI_INTERNALS__.invoke=async(name,args)=>{
 if(name==='plugin:event|listen'){const id=++nextId;listeners.set(id,args);return id}
 if(name==='plugin:event|unlisten'){listeners.delete(args.eventId);return}
 if(name==='plugin:window|is_maximized')return false;
 if(name==='plugin:window|close'||name==='plugin:window|destroy'){closeCalls++;return}
 assert(name==='dispatch_app_command','unexpected native call '+name);
 const c=args.command,p=c.payload,ok=payload=>({ok:true,payload}),fail=message=>({ok:false,error:{message}});
 assert(c.source==='ui.frontend'&&c.target==='runtime.elaina'&&['settings_read','settings_write'].includes(c.kind),'workbench owner route');commands.push(copy(c));
 if(p.action==='stardust_chat_handoff_ready'){assert(c.kind==='settings_write','handoff readiness write');return ok({pending:false});}
 if(p.scope==='runtime_config')return ok(copy(saved));
 if(p.scope==='stardust_resources'||p.scope==='stardust_knowledgebases')return ok([]);
 if(p.scope==='model_catalog')return ok({version:1,providers:{Alpha:await entry(saved.providers.Alpha,['a','c']),Beta:await entry(saved.providers.Beta,['b','translate','d']),Chapter:await entry(saved.providers.Chapter,['chapter','lumos'])}});
 if(p.scope==='dialogue_history')return ok([]);
 if(p.scope==='stardust_assistants')return ok(copy(chatCatalog()));
 if(p.scope==='stardust_chat_tool_catalog')return ok(copy(toolCatalog));
 if(p.scope==='stardust_assistant_presets')return ok([copy(conductorPreset)]);
 if(p.scope==='stardust_assistant_tool_grants')return ok(copy(toolGrants.get(p.assistant_id)??[]));
 if(p.action==='stardust_assistant_tool_revoke'){toolGrants.set(p.assistant_id,(toolGrants.get(p.assistant_id)??[]).filter(g=>g.tool!==p.tool));return ok(copy(toolGrants.get(p.assistant_id)))}
 if(p.action==='stardust_chat_tool_decision'){decisions.push(copy(p));return ok({success:true})}
 if(p.action==='stardust_assistants_save'){
  const previous=chatCatalog();assert(p.expected_revision===previous.revision&&p.catalog.revision===previous.revision,'stale chat workspace revision');
  const next=copy(p.catalog);assert(next.assistants.some(w=>w.id==='default')&&next.assistants.some(w=>w.id===next.selectedId),'selected/default workspace missing');
  next.revision=previous.revision+1;for(const w of next.assistants){const old=previous.assistants.find(v=>v.id===w.id);assert(w.revision===(old?.revision??1),'stale chat workspace record');const shape=({revision,...value})=>canonical(value);w.revision=old?old.revision+(shape(old)===shape(w)?0:1):1;}
  saved.stardust.workbench.chatWorkspaces=copy(next);if(holdWorkspace){holdWorkspace=false;return await new Promise(resolve=>workspaceRelease=()=>resolve(ok(copy(next))))}return ok(copy(next));
 }
 if(p.action==='stardust_choose_output_directory')return ok(directoryMode==='cancelled'?{status:'cancelled',path:null}:{status:'selected',path:'/fixture/chat-exports'});
 if(p.action==='stardust_chat_export'){
  const topic=records.get(p.topic_id);assert(topic&&topic.revision===p.expected_revision&&p.save_as===true,'chat export source/revision mismatch');assert(!('text'in p)&&!('base64'in p),'frontend supplied chat export content');
  if(exportMode==='error')return fail('native conversation export failed');const filename=topic.id+'.'+({markdown:'md',json:'json',html:'html'}[p.format]);
  exports.push({topicId:topic.id,revision:topic.revision,format:p.format,source:copy(topic)});if(['unsupported','wrong-source','wrong-revision'].includes(exportMode))return ok({status:'unsupported',data:{filename,mimeType:'text/plain',base64:base64(exportBytes(topic)),sourceId:exportMode==='wrong-source'?'foreign-topic':topic.id,sourceRevision:exportMode==='wrong-revision'?topic.revision+1:topic.revision,outputDirectory:'/fixture/chat-exports'}});let result={status:exportMode==='cancelled'?'cancelled':'saved',filename,...(exportMode==='cancelled'?{}:{path:'/fixture/chat-exports/'+filename})};
  if(holdExport){holdExport=false;return await new Promise(resolve=>exportRelease=()=>resolve(ok(copy(result))))}return ok(result);
 }
 if(p.scope==='stardust_chat_topics'){
  const snapshot=listing(p.purpose);
  if(holdList){holdList=false;return await new Promise(resolve=>heldList=()=>resolve(fail('obsolete list failure')))}return ok(copy(snapshot));
 }
 if(p.scope==='stardust_chat_search'){
  const terms=p.query.trim().split(/\s+/).map(term=>term.toLowerCase());const hits=[];
  for(const t of records.values())for(const e of t.exchanges){
   const hit=(text,responseId)=>{if(terms.every(term=>text.toLowerCase().includes(term)))hits.push({topicId:t.id,topicTitle:t.title,purpose:t.purpose,assistantId:t.assistantId,exchangeId:e.id,responseId,snippet:text.slice(0,120),createdAt:e.createdAt})};
   hit(e.input,null);for(const r of e.responses)hit(r.text,r.id);
  }
  return ok(hits.sort((a,b)=>b.createdAt.localeCompare(a.createdAt)||(b.responseId??b.exchangeId).localeCompare(a.responseId??a.exchangeId)).slice(0,50));
 }
 if(p.scope==='stardust_resource_content'){if(contentFails)return fail('source unreadable');assert(p.resource_id==='res.alpha'&&p.revision===2,'the preview read another revision');return ok({resource:{id:'res.alpha'},revision:{revision:2},text:ALPHA_TEXT,pages:[{page:null,text:ALPHA_TEXT}]})}
 if(p.scope==='stardust_chat_topic'){
  const snapshot=copy(records.get(p.topic_id));assert(snapshot,'missing topic read');
  if(holdRead){holdRead=false;return await new Promise(resolve=>heldRead=(failure=false)=>resolve(failure?fail('obsolete topic failure'):ok(snapshot)))}return ok(snapshot);
 }
 if(p.action==='save_stardust_config'){
  assert(canonical(p.expected_stardust)===canonical(saved.stardust),'missing Stardust CAS');saved.stardust=copy(p.stardust);return ok({success:true,stardust:copy(saved.stardust)});
 }
 if(p.action==='stardust_chat_create'){
  assert(!Object.hasOwn(p,'settings'),'new UI topic should capture fresh server defaults');const defaults=saved.stardust.workbench;const workspace=chatCatalog().assistants.find(w=>w.id===(p.assistant_id??'default'));assert(workspace&&(!p.assistant_revision||p.assistant_revision===workspace.revision),'new chat workspace invalid/stale');
  const id='topic.'+(++serial),time=stamp(),t={id,assistantId:workspace.id,purpose:p.purpose,title:p.title,settings:{models:copy(p.purpose==='chat'?defaults.chat.defaultModels:defaults.translation.defaultModels).map(({streaming_tools,...route})=>route),systemPrompt:p.purpose==='chat'?defaults.chat.systemPrompt:'',maxContextMessages:defaults.chat.maxContextMessages,sourceLanguage:defaults.translation.sourceLanguage,targetLanguage:defaults.translation.targetLanguage},revision:1,createdAt:time,updatedAt:time,pinnedPosition:null,openedAt:null,draft:'',selectedRootId:null,exchanges:[]};
  if(p.purpose==='chat'&&p.assistant_id)t.settings=copy(workspace.settings);
  records.set(id,t);return ok(copy(t));
 }
 const t=records.get(p.topic_id);
 if(p.action==='stardust_chat_rename'){
  if(failRename){failRename=false;return fail('rename failed')}t.title=p.title;t.revision++;t.updatedAt=stamp();return ok(copy(t));
 }
 if(p.action==='stardust_chat_delete'){
  if(failDelete){failDelete=false;return ok({success:true,deleted:false})}return ok({success:true,deleted:records.delete(p.topic_id)});
 }
 // Topic list state never changes the revision, like the repository.
 if(['stardust_chat_pin','stardust_chat_open','stardust_chat_draft'].includes(p.action)&&!t)return fail('missing topic');
 if(p.action==='stardust_chat_open'){t.openedAt=stamp();return ok({success:true})}
 if(p.action==='stardust_chat_draft'){assert(typeof p.draft==='string','draft must be text');t.draft=p.draft;return ok({success:true})}
 if(p.action==='stardust_chat_pin'){
  const group=Array.from(records.values()).filter(v=>v.assistantId===t.assistantId&&v.purpose===t.purpose);
  if(p.pinned&&t.pinnedPosition==null)t.pinnedPosition=Math.max(-1,...group.map(v=>v.pinnedPosition??-1))+1;
  else if(!p.pinned&&t.pinnedPosition!=null){for(const v of group)if(v.pinnedPosition!=null&&v.pinnedPosition>t.pinnedPosition)v.pinnedPosition--;t.pinnedPosition=null}
  return ok(copy(listing()));
 }
 if(p.action==='stardust_chat_reorder'){
  const pinned=Array.from(records.values()).filter(v=>v.assistantId===p.assistant_id&&v.purpose===p.purpose&&v.pinnedPosition!=null);
  if(p.topic_ids.length!==pinned.length||new Set(p.topic_ids).size!==pinned.length||!pinned.every(v=>p.topic_ids.includes(v.id)))return fail('WORKBENCH_PINNED_SET_CONFLICT');
  p.topic_ids.forEach((id,index)=>{records.get(id).pinnedPosition=index});return ok(copy(listing()));
 }
 if(p.action==='stardust_chat_send'){
  if(failSend){failSend=false;return fail('provider dispatch failed')}
  assert(p.models.length>=1&&p.models.length<=4&&!p.models.some(r=>Object.hasOwn(r,'streaming_tools')),'explicit bounded text-only choices');
  assert(!t.exchanges.some(e=>e.responses.some(active)),'overlapping send');assert(!(p.parent_response_id&&p.edit_exchange_id),'parent and edit together');
  let parent;
  if(p.edit_exchange_id){const edited=t.exchanges.find(e=>e.id===p.edit_exchange_id);if(!edited)return fail('missing edited exchange');parent=edited.parentResponseId}
  else if(p.parent_response_id)parent=p.parent_response_id;
  else{const next=stardustChatContinuation(activeStardustChatPath(t));if(next.choiceRequired)return fail('select a response first');parent=next.parentResponseId}
  if(parent&&owning(t,parent)[1]?.status!=='completed')return fail('Continuation parent must be a completed response');
  const cites=citeNext;citeNext=false;
  const e={id:'exchange.'+(++serial),input:p.input,parentResponseId:parent??null,contextSnapshot:cites?{resources:[{id:'res.alpha',revision:2},{id:'res.beta',revision:2}],collections:[],excerpts:[citedExcerpt('cite.alpha','res.alpha','Alpha source',3,4,'line three cited\\nline four cited'),citedExcerpt('cite.beta','res.beta','Beta source',1,1,'beta excerpt text')]}:{resources:[],collections:[],excerpts:[]},languages:p.languages?copy(p.languages):null,...(p.tools?{tools:copy(p.tools)}:{}),responses:p.models.map(route=>({id:'response.'+(++serial),route:copy(route),status:'queued',text:'',seq:0,selectedExchangeId:null})),selectedResponseId:null,createdAt:stamp()};
  t.exchanges.push(e);activate(t,e.id);t.revision++;t.updatedAt=stamp();t.draft='';
  const accepted={topicId:t.id,exchangeId:e.id,responseIds:e.responses.map(r=>r.id),revision:t.revision,topic:copy(t)};
  if(malformedAccepted){malformedAccepted=false;accepted.responseIds.push(accepted.responseIds[0])}
  if(wrongWorkspaceAccepted){wrongWorkspaceAccepted=false;accepted.topic.assistantId='foreign_workspace'}
  if(holdAccepted){holdAccepted=false;return await new Promise(resolve=>acceptedRelease=()=>resolve(ok(accepted)))}return ok(accepted);
 }
 if(p.action==='stardust_chat_select_response'){
  const e=t.exchanges.find(e=>e.id===p.exchange_id),r=e.responses.find(r=>r.id===p.response_id);assert(r,'select a missing response');e.selectedResponseId=r.id;activate(t,e.id);t.revision++;t.updatedAt=stamp();return ok(copy(t));
 }
 if(p.action==='stardust_chat_regenerate'){
  assert(!t.exchanges.some(e=>e.responses.some(active)),'regenerate while active');const e=t.exchanges.find(e=>e.id===p.exchange_id);if(!e)return fail('missing exchange');
  const r={id:'response.'+(++serial),route:copy(p.route),status:'queued',text:'',seq:0,selectedExchangeId:null};e.responses.push(r);e.selectedResponseId=r.id;activate(t,e.id);t.revision++;t.updatedAt=stamp();
  return ok({topicId:t.id,exchangeId:e.id,responseIds:[r.id],revision:t.revision,topic:copy(t)});
 }
 if(p.action==='stardust_chat_select_branch'){activate(t,p.exchange_id);t.revision++;t.updatedAt=stamp();return ok(copy(t))}
 if(p.action==='stardust_chat_delete_message'){
  const doomed=new Set([p.message_id]);for(let grew=true;grew;){grew=false;for(const e of t.exchanges){if(!doomed.has(e.id)&&doomed.has(e.parentResponseId)){doomed.add(e.id);grew=true}for(const r of e.responses)if(doomed.has(e.id)&&!doomed.has(r.id)){doomed.add(r.id);grew=true}}}
  if(t.exchanges.some(e=>e.responses.some(r=>doomed.has(r.id)&&active(r))))return fail('Stop the answers in this branch before deleting it');
  // A deleted selection passes to the newest remaining sibling.
  t.exchanges=t.exchanges.filter(e=>!doomed.has(e.id));
  for(const e of t.exchanges){e.responses=e.responses.filter(r=>!doomed.has(r.id));if(doomed.has(e.selectedResponseId))e.selectedResponseId=e.responses.at(-1)?.id??null;for(const r of e.responses)if(doomed.has(r.selectedExchangeId))r.selectedExchangeId=t.exchanges.filter(x=>x.parentResponseId===r.id).at(-1)?.id??null}
  if(doomed.has(t.selectedRootId))t.selectedRootId=t.exchanges.filter(x=>!x.parentResponseId).at(-1)?.id??null;
  t.revision++;t.updatedAt=stamp();return ok(copy(t));
 }
 if(p.action==='stardust_chat_cancel'){
  const e=t.exchanges.find(e=>e.id===p.exchange_id);for(const r of e.responses)if(active(r)&&(!p.response_id||r.id===p.response_id)){r.status='cancelled';r.seq++;}t.revision++;t.updatedAt=stamp();return ok(copy(t));
 }
 throw Error('unexpected protocol '+JSON.stringify(p));
};
const emit=async(event,payload)=>{for(const[id,args]of Array.from(listeners))if(args.event===event)await callbacks.get(args.handler)?.({event,id,payload})};
const envelope=(t,e,r,status,text,seq,revision)=>({id:'event.'+(++serial),source:'service.stardust.chat',target:'ui.frontend',correlation_id:e.id,status:status==='completed'?'finished':status==='failed'?'failed':status==='cancelled'?'cancelled':'delta',payload:{owner:'stardust',workspace:t.purpose,event:status==='completed'?'chat_response_finished':status==='failed'?'chat_response_failed':status==='cancelled'?'chat_response_cancelled':'chat_response_delta',topic_id:t.id,exchange_id:e.id,response_id:r.id,provider:r.route.provider,model:r.route.model,text,status,seq,revision}});
const advance=async(t,e,r,status,text,seq=r.seq+1,revision=t.revision+1)=>{r.status=status;r.text=text;r.seq=seq;t.revision=Math.max(t.revision,revision);t.updatedAt=stamp();if(status==='failed')r.error='partial provider failure';if(status==='completed'&&e.responses.length===1)e.selectedResponseId=r.id;const event=envelope(t,e,r,status,text,seq,revision);if(r.error)event.payload.error=r.error;await emit('object-event',event)};
function Fixture(){const[key,setKey]=useState(0);window.remountWorkbench=()=>setKey(k=>k+1);return <App key={key}/>}
createRoot(document.getElementById('root')).render(<Fixture/>);
const nav=id=>{const node=document.querySelector('[data-stardust-navigation="'+id+'"]');return node},close=()=>document.querySelector('[data-conversation-navigation="close"]');
const AREA_OF={chat:'workshop',translation:'workshop',drawing:'workshop',code:'workshop',files:'workshop',knowledge:'workshop',notes:'workshop',settings:'workshop',conversation:'turbulence',activities:'turbulence'};
// Navigate like a user: the rail inside 魔女工坊, back buttons elsewhere, area cards from home.
const go=async id=>{
 await pause();
 if(!nav(id)&&id==='home'){for(let i=0;i<3&&!document.querySelector('[data-stardust-area-card]');i++){const back=document.querySelector('[data-conversation-navigation="back"]');if(!back)break;back.click();await pause()}return}
 if(!nav(id)&&AREA_OF[id]){if(!document.querySelector('[data-stardust-area-card]'))await go('home');document.querySelector('[data-stardust-area-card="'+AREA_OF[id]+'"]')?.click();await wait(()=>nav(id))}
 nav(id).click()
};
const uiRoot=()=>{const name=document.querySelector('[data-stardust-workspace]')?.dataset.stardustWorkspace;return ['chat','translation'].includes(name)?document.querySelector('[data-stardust-chat-workspace="'+name+'"]')??document:document};
const field=label=>uiRoot().querySelector('[aria-label="'+label+'"]');
const btn=(text,root=uiRoot())=>Array.from(root.querySelectorAll('button')).find(b=>b.textContent.trim()===text);
const input=async(label,value)=>{const e=field(label);assert(e,'missing '+label);const type=e.tagName==='TEXTAREA'?HTMLTextAreaElement:HTMLInputElement;Object.getOwnPropertyDescriptor(type.prototype,'value').set.call(e,value);e.dispatchEvent(new Event('input',{bubbles:true}));await pause()};
const choose=(name,value)=>pick(name,JSON.stringify(value));
const chooseLanguage=(label,value)=>pick(field(label)??label,value);
const card=id=>document.querySelector('[data-stardust-response-id="'+id+'"]');
const topicButton=id=>document.querySelector('[data-stardust-topic-id="'+id+'"]');
const sendCalls=()=>commands.filter(c=>c.payload.action==='stardust_chat_send');
const cancelCalls=()=>commands.filter(c=>c.payload.action==='stardust_chat_cancel');
const checks=[];let layout;
(async()=>{
 await wait(()=>document.querySelector('[data-stardust-area-card="workshop"]'),'real App router');await go('chat');await wait(()=>btn('创建话题')&&!btn('创建话题').disabled);
 btn('新话题').click();await wait(()=>field('聊天消息'));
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
 assert(card(a.id).querySelector('[data-stardust-message-format]')||card(a.id).querySelector('.whitespace-pre-wrap'),'answer message renderer missing');
 assert(sendCalls()[0].payload.models[0].thinking_mode==='disabled'&&!Object.hasOwn(sendCalls()[0].payload.models[0],'streaming_tools'),'tools or thinking route drift');
 await advance(first,firstExchange,b,'running','B newer revision',1,10);await advance(first,firstExchange,a,'running','A independently later seq',2,9);
 await wait(()=>card(a.id).textContent.includes('A independently later seq')&&card(b.id).textContent.includes('B newer revision'),'cross-model revision suppressed text');
 for(const mutate of [e=>e.source='engine.dialogue',e=>e.target='ui.other',e=>e.payload.owner='lumos',e=>e.payload.workspace='translation',e=>e.correlation_id='wrong',e=>e.payload.topic_id='other',e=>e.payload.exchange_id='wrong',e=>e.payload.response_id='wrong',e=>e.payload.provider='Chapter',e=>e.payload.model='chapter',e=>e.status='finished']){const bad=envelope(first,firstExchange,a,'running','UNTRUSTED',99,99);mutate(bad);await emit('object-event',bad)}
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
 checks.push('verbatim input and explicit independent model choices','pre-ack and per-response streaming sequence merge','owner/topic/exchange/response/provider event fences','comparison selection and exact continuation ancestry','partial errors, individual/all stop and failed-only retry');
 // Cited excerpts become numbered chips that open their source in the right panel.
 citeNext=true;await input('聊天消息','cite the sources');btn('发送').click();await wait(()=>first.exchanges.length===4&&!field('聊天消息').disabled);
 const cited=latest(first);await advance(first,cited,cited.responses[0],'completed','答案见 [cite.alpha]，也见 [citationId: cite.beta, cite.alpha] 与 [cite.unknown]。');await advance(first,cited,cited.responses[1],'completed','B');
 await wait(()=>card(cited.responses[0].id)?.querySelector('[data-stardust-citation="cite.alpha"]'),'citation chips not rendered');
 const citationChips=Array.from(card(cited.responses[0].id).querySelectorAll('[data-stardust-citation]')).map(c=>c.dataset.stardustCitation+':'+c.textContent);
 assert(JSON.stringify(citationChips)===JSON.stringify(['cite.alpha:1','cite.beta:2','cite.alpha:1'])&&card(cited.responses[0].id).textContent.includes('[cite.unknown]'),'citation chips wrong: '+citationChips);
 card(cited.responses[0].id).querySelector('[data-stardust-citation="cite.alpha"]').click();
 await wait(()=>document.querySelector('[data-stardust-citation-preview="cite.alpha"] [data-cited-line]'),'the citation preview did not open');
 const citedPreview=document.querySelector('[data-stardust-citation-preview="cite.alpha"]');
 assert(!document.querySelector('[data-stardust-chat-panel]').hidden&&citedPreview.querySelectorAll('[data-cited-line]').length===2&&citedPreview.textContent.includes('line three cited')&&citedPreview.textContent.includes('line one')&&!citedPreview.textContent.includes('line eight'),'cited lines or their context are wrong');
 btn('关闭',citedPreview).click();await wait(()=>!document.querySelector('[data-stardust-citation-preview]'));contentFails=true;
 card(cited.responses[0].id).querySelector('[data-stardust-citation="cite.beta"]').click();
 await wait(()=>document.querySelector('[data-stardust-citation-preview="cite.beta"] [data-stardust-citation-excerpt]'),'the unreadable source did not fall back to the excerpt');
 assert(document.querySelector('[data-stardust-citation-preview="cite.beta"]').textContent.includes('beta excerpt text'),'fallback excerpt missing');contentFails=false;
 btn('关闭',document.querySelector('[data-stardust-citation-preview]')).click();
 btn('选择此回答',card(cited.responses[0].id)).click();await wait(()=>cited.selectedResponseId===cited.responses[0].id);
 checks.push('cited excerpts render as numbered chips that open their lines in the right panel, or the excerpt when the source cannot be read');

 // The server keeps jobs across workspace and window lifetimes; old UI replies
 // must not clear a newly mounted composer or cancel a background request.
 await input('聊天消息','background job');holdAccepted=true;btn('发送').click();await wait(()=>acceptedRelease);const background=latest(first);
 const cancelsBefore=cancelCalls().length,sendsBeforeReopen=sendCalls().length;assert(close().disabled,'pending send did not protect native close');await go('translation');await pause();assert(document.querySelector('[data-stardust-chat-workspace="chat"]'),'pending send navigated away');
 window.remountWorkbench();await go('chat');await wait(()=>field('聊天消息')&&!field('聊天消息').disabled);await input('聊天消息','new mount draft');
 acceptedRelease();acceptedRelease=null;await pause();await pause();assert(field('聊天消息').value==='new mount draft','old accepted reply cleared new mount draft');
 close().click();await wait(()=>closeCalls===1);assert(cancelCalls().length===cancelsBefore,'close cancelled durable chat job');
 window.remountWorkbench();await go('chat');await wait(()=>card(background.responses[0].id));
 await advance(first,background,background.responses[0],'running','recover partial');await advance(first,background,background.responses[1],'running','recover second');
 // A backend restart explicitly marks unfinished work interrupted, preserving text.
 for(const r of background.responses){r.status='interrupted';r.seq++}first.revision++;first.updatedAt=stamp();
 window.remountWorkbench();await go('chat');await wait(()=>card(background.responses[0].id)?.dataset.responseStatus==='interrupted');
 assert(card(background.responses[0].id).textContent.includes('recover partial')&&btn('发送'),'interrupted recovery discarded partial or locked composer');assert(sendCalls().length===sendsBeforeReopen,'remount replayed a provider request');

 // Superseded reads, including failures, cannot overwrite a fresh selected topic.
 holdRead=true;holdList=true;btn('重新读取').click();await wait(()=>heldRead&&heldList);btn('重新读取').click();await pause();await pause();heldRead(true);heldRead=null;heldList();heldList=null;
 await pause();await pause();assert(!document.body.textContent.includes('obsolete topic failure')&&!document.body.textContent.includes('obsolete list failure'),'superseded read error shown');
 btn('新话题').click();await wait(()=>records.size===2&&field('聊天消息')&&!field('聊天消息').disabled);const second=Array.from(records.values())[1];
 holdRead=true;topicButton(first.id).click();await wait(()=>heldRead);topicButton(second.id).click();await wait(()=>topicButton(second.id)?.getAttribute('aria-current')==='page');heldRead();heldRead=null;await pause();assert(topicButton(second.id).getAttribute('aria-current')==='page','late topic read selected old topic');
 btn('重命名').click();await wait(()=>field('话题名称'));await input('话题名称','renamed ordinary');failRename=true;btn('保存名称').click();await wait(()=>document.body.textContent.includes('rename failed'));assert(field('话题名称').value==='renamed ordinary','rename failure lost draft');
 btn('保存名称').click();await wait(()=>second.title==='renamed ordinary'&&!field('话题名称'));
 btn('删除话题').click();await wait(()=>btn('确认删除'));failDelete=true;btn('确认删除').click();await wait(()=>document.body.textContent.includes('话题未删除'));assert(topicButton(second.id),'false deletion removed topic locally');
 btn('确认删除').click();await wait(()=>!records.has(second.id)&&!topicButton(second.id));
 checks.push('workspace/window background jobs and old-mount acknowledgement fence','interrupted readback retains partial text without replay','stale read success/error fences','rename failure retry and delete acknowledgement');

 await go('settings');await wait(()=>field('聊天系统提示词'));
 await input('聊天系统提示词','new independent chat prompt');await input('上下文消息数','12');await chooseLanguage('默认源语言','en');await chooseLanguage('默认目标语言','ja');
 btn('保存全部默认设置').click();await wait(()=>saved.stardust.workbench.chat.systemPrompt==='new independent chat prompt'&&!close().disabled);
 assert(saved.stardust.workbench.chat.maxContextMessages===12&&saved.stardust.workbench.translation.targetLanguage==='ja','independent defaults not persisted');
 assert(saved.stardust.workbench.future==='preserved'&&saved.stardust.workbench.chat.future==='chat additive'&&saved.stardust.workbench.translation.future==='translation additive','additive workbench fields lost');
 assert(canonical(unrelated)===canonical({companion:saved.companion,reason_primary:saved.reason_primary,traveler:saved.traveler,chapter:{modelPrimary:saved.stardust.modelPrimary,persona:saved.stardust.persona,promptPresets:saved.stardust.promptPresets}}),'chapter/Lumos owner changed');
 await go('chat');await wait(()=>field('聊天消息'));assert(first.settings.systemPrompt==='ordinary chat prompt','global save mutated existing captured defaults');
 btn('新话题').click();await wait(()=>records.size===2);const fresh=Array.from(records.values()).find(t=>t.id!==first.id);await wait(()=>topicButton(fresh.id)?.getAttribute('aria-current')==='page');
 assert(fresh.settings.systemPrompt==='ordinary chat prompt'&&fresh.settings.maxContextMessages===40,'global defaults overwrote migrated workspace defaults');
 document.querySelector('[data-stardust-request-options]').open=true;
 const picker=document.querySelector('[data-stardust-model-set="stardust-chat-model"]');btn('添加模型',picker).click();await pause();btn('添加模型',picker).click();await pause();assert(btn('添加模型',picker).disabled,'more than four choices permitted');
 await choose('stardust-chat-model-2',['Alpha','c']);await choose('stardust-chat-model-3',['Beta','d']);
 await input('聊天消息','four routes');btn('发送').click();await wait(()=>fresh.exchanges.length===1&&!field('聊天消息').disabled);assert(latest(fresh).responses.length===4,'four-model request not represented');btn('停止全部').click();await wait(()=>latest(fresh).responses.every(r=>r.status==='cancelled'));
 // Empty choices stay empty rather than silently using the chapter route.
 for(let i=0;i<4;i++){picker.querySelector('[aria-label="移除模型 1"]').click();await pause()}
 await input('聊天消息','no implicit route');const sendsBefore=sendCalls().length;btn('发送').click();await wait(()=>document.body.textContent.includes('请选择 1–4 个模型'));assert(sendCalls().length===sendsBefore&&field('聊天消息').value==='no implicit route','empty choices used hidden fallback or discarded draft');
 btn('添加模型',picker).click();await pause();await choose('stardust-chat-model-0',['Alpha','a']);failSend=true;btn('发送').click();await wait(()=>document.body.textContent.includes('provider dispatch failed')&&!field('聊天消息').disabled);assert(field('聊天消息').value==='no implicit route','send failure lost draft');
 malformedAccepted=true;btn('发送').click();await wait(()=>document.body.textContent.includes('响应标识不匹配')&&!field('聊天消息').disabled);assert(field('聊天消息').value==='no implicit route','malformed ack cleared draft');btn('重新读取').click();await wait(()=>card(latest(fresh).responses[0].id));btn('停止全部').click();await wait(()=>latest(fresh).responses.every(r=>r.status==='cancelled'));
 wrongWorkspaceAccepted=true;await input('聊天消息','retain wrong owner draft');btn('发送').click();await wait(()=>document.body.textContent.includes('响应标识不匹配')&&!field('聊天消息').disabled);assert(field('聊天消息').value==='retain wrong owner draft','wrong workspace acknowledgement cleared draft');btn('重新读取').click();await wait(()=>card(latest(fresh).responses[0].id));btn('停止全部').click();await wait(()=>latest(fresh).responses.every(r=>r.status==='cancelled'));
 checks.push('wrong workspace acknowledgement rejected without clearing draft','global defaults CAS preserves migrated workspace and existing topic settings','four-model controls and empty-choice rejection','failed send and malformed acknowledgement preserve draft');

 // Pin state and openings are list state: they keep revisions, survive a remount
 // and reopen the last opened topic with its unsent draft.
 const menu=async(id,action)=>{topicButton(id).dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,clientX:60,clientY:220}));let item;for(let i=0;i<90&&!(item&&!item.hasAttribute('data-disabled'));i++){await pause();item=document.querySelector('[role="menuitem"][data-action="'+action+'"]')}assert(item&&!item.hasAttribute('data-disabled'),'topic menu action unavailable '+action);item.click();await pause()};
 const listed=()=>Array.from(document.querySelectorAll('[data-stardust-topic-id]')).map(e=>e.dataset.stardustTopicId);
 const revisions=()=>canonical([first.revision,fresh.revision]),stateBefore=revisions();
 assert(canonical(listed())===canonical([fresh.id,first.id])&&!document.querySelector('[data-stardust-topic-group="pinned"]'),'unpinned topics not newest first');
 await menu(first.id,'pin');await wait(()=>topicButton(first.id)?.dataset.stardustTopicPinned==='true'&&listed()[0]===first.id,'pinned topic did not lead');
 assert(fresh.draft==='retain wrong owner draft','switching topics did not save the composer draft');
 await menu(fresh.id,'pin');await wait(()=>canonical(listed())===canonical([first.id,fresh.id])&&topicButton(fresh.id)?.dataset.stardustTopicPinned==='true','second pin did not append');
 await menu(fresh.id,'move-up');await wait(()=>canonical(listed())===canonical([fresh.id,first.id]),'move up did not reorder');
 const reorder=commands.filter(c=>c.payload.action==='stardust_chat_reorder').at(-1).payload;assert(reorder.assistant_id==='default'&&reorder.purpose==='chat'&&canonical(reorder.topic_ids)===canonical([fresh.id,first.id]),'reorder did not name the pinned set');
 assert(revisions()===stateBefore,'pinning changed topic revisions');
 await wait(()=>topicButton(fresh.id)?.getAttribute('aria-current')==='page'&&!field('聊天消息').disabled);await input('聊天消息','unsent across restart');await wait(()=>fresh.draft==='unsent across restart','draft not saved after a typing pause');
 topicButton(first.id).click();await wait(()=>topicButton(first.id)?.getAttribute('aria-current')==='page'&&!field('聊天消息').disabled);
 window.remountWorkbench();await go('chat');await wait(()=>topicButton(first.id)?.getAttribute('aria-current')==='page'&&!field('聊天消息').disabled,'last opened topic not reopened');
 assert(canonical(listed())===canonical([fresh.id,first.id]),'pinned order lost after remount');
 topicButton(fresh.id).click();await wait(()=>field('聊天消息')?.value==='unsent across restart'&&!field('聊天消息').disabled,'draft not restored after remount');
 const freshSends=fresh.exchanges.length;btn('发送').click();await wait(()=>fresh.exchanges.length===freshSends+1&&!field('聊天消息').disabled&&field('聊天消息').value==='');btn('停止全部').click();await wait(()=>latest(fresh).responses.every(r=>r.status==='cancelled'));
 await new Promise(resolve=>setTimeout(resolve,700));assert(fresh.draft==='','sent text was saved back as a draft');
 await menu(first.id,'unpin');await wait(()=>!topicButton(first.id)?.dataset.stardustTopicPinned&&canonical(listed())===canonical([fresh.id,first.id]),'unpin did not close the pinned group');
 checks.push('pin, move and unpin through the topic menu keep revisions','last opened topic and pinned order survive remount','unsent draft saved after a pause and on switch, restored after remount, cleared by send');

 // The view shows the active path; other versions of inputs and answers sit behind switchers.
 const versions=(scope,label)=>scope?.querySelector('[data-stardust-versions="'+label+'"] [data-stardust-version]')?.dataset.stardustVersion;
 const article=id=>document.querySelector('[data-stardust-exchange-id="'+id+'"]');
 const confirmDelete=async scope=>{await wait(()=>btn('确认删除',scope));btn('确认删除',scope).click()};
 btn('新话题').click();await wait(()=>records.size===3&&field('聊天消息')&&!field('聊天消息').disabled);
 const tree=Array.from(records.values()).find(t=>![first.id,fresh.id].includes(t.id)&&t.purpose==='chat');
 await input('聊天消息','tree root');btn('发送').click();await wait(()=>tree.exchanges.length===1&&!field('聊天消息').disabled);
 const firstStep=tree.exchanges[0],[ra,rb]=firstStep.responses;
 await advance(tree,firstStep,ra,'completed','root A');await advance(tree,firstStep,rb,'completed','root B');
 await wait(()=>card(ra.id)?.dataset.responseStatus==='completed'&&card(rb.id)?.dataset.responseStatus==='completed');
 btn('选择此回答',card(rb.id)).click();await wait(()=>firstStep.selectedResponseId===rb.id&&!card(ra.id)&&versions(card(rb.id),'回答版本')==='2/2','choice did not collapse the comparison');
 card(rb.id).querySelector('[aria-label="上一个回答版本"]').click();await wait(()=>firstStep.selectedResponseId===ra.id&&card(ra.id)&&!card(rb.id),'answer switcher did not show the sibling');
 btn('重新生成',card(ra.id)).click();await wait(()=>firstStep.responses.length===3);const regen=firstStep.responses[2];
 const regenCall=commands.filter(c=>c.payload.action==='stardust_chat_regenerate').at(-1).payload;assert(regenCall.exchange_id===firstStep.id&&canonical(regenCall.route)===canonical(ra.route),'regeneration did not reuse the route');
 await wait(()=>card(regen.id)&&!card(ra.id)&&versions(card(regen.id),'回答版本')==='3/3','regenerated answer not shown');
 await advance(tree,firstStep,regen,'running','regen partial');await wait(()=>card(regen.id).textContent.includes('regen partial'));
 await advance(tree,firstStep,regen,'completed','regen done');await wait(()=>card(regen.id)?.dataset.responseStatus==='completed'&&btn('发送'));
 await input('聊天消息','second turn');btn('发送').click();await wait(()=>tree.exchanges.length===2&&!field('聊天消息').disabled);
 const secondStep=tree.exchanges[1];assert(sendCalls().at(-1).payload.parent_response_id===regen.id&&secondStep.parentResponseId===regen.id,'continuation ignored the regenerated answer');
 for(const r of secondStep.responses)await advance(tree,secondStep,r,'completed','second '+r.id);
 await wait(()=>secondStep.responses.every(r=>card(r.id)?.dataset.responseStatus==='completed'));btn('选择此回答',card(secondStep.responses[0].id)).click();await wait(()=>secondStep.selectedResponseId===secondStep.responses[0].id);
 btn('编辑',article(firstStep.id)).click();await wait(()=>field('修改输入'));await input('修改输入','tree root edited');btn('发送修改',article(firstStep.id)).click();
 await wait(()=>tree.exchanges.length===3&&!article(firstStep.id)&&!article(secondStep.id),'the edited first input did not replace the path');
 const editedStep=tree.exchanges[2],editCall=sendCalls().at(-1).payload;assert(editCall.edit_exchange_id===firstStep.id&&!Object.hasOwn(editCall,'parent_response_id')&&editedStep.parentResponseId===null&&editedStep.input==='tree root edited','edit was not sent as a sibling');
 await wait(()=>versions(article(editedStep.id),'输入版本')==='2/2');
 for(const r of editedStep.responses)await advance(tree,editedStep,r,'completed','edited '+r.id);
 await wait(()=>editedStep.responses.every(r=>card(r.id)?.dataset.responseStatus==='completed'));
 article(editedStep.id).querySelector('[aria-label="上一个输入版本"]').click();
 await wait(()=>article(firstStep.id)&&article(secondStep.id)&&card(regen.id)&&!article(editedStep.id),'switching versions did not restore the earlier branch');
 btn('删除',article(secondStep.id)).click();await confirmDelete(article(secondStep.id));
 await wait(()=>!tree.exchanges.some(e=>e.id===secondStep.id)&&!article(secondStep.id)&&article(firstStep.id),'deleting an input left its branch');
 btn('删除回答',card(regen.id)).click();await confirmDelete(card(regen.id));
 await wait(()=>!firstStep.responses.some(r=>r.id===regen.id)&&firstStep.selectedResponseId===rb.id&&card(rb.id),'a deleted answer did not hand over to the newest sibling');

 // A long history opens at its end with a bounded number of rendered steps,
 // follows streaming at the bottom and keeps a scrolled-up position.
 const longTopic={id:'topic.long',assistantId:'default',purpose:'chat',title:'long history',settings:copy(tree.settings),revision:1,createdAt:stamp(),updatedAt:stamp(),pinnedPosition:null,openedAt:null,draft:'',selectedRootId:'long.0',exchanges:[]};
 for(let i=0;i<60;i++){const parent=longTopic.exchanges.at(-1)?.responses[0],running=i===59;const e={id:'long.'+i,input:'long input '+i,parentResponseId:parent?.id??null,contextSnapshot:{resources:[],collections:[],excerpts:[]},languages:null,responses:[{id:'long.r'+i,route:{provider:'Alpha',model:'a'},status:running?'running':'completed',text:'long answer '+i,seq:1,selectedExchangeId:null}],selectedResponseId:running?null:'long.r'+i,createdAt:stamp()};if(parent)parent.selectedExchangeId=e.id;longTopic.exchanges.push(e)}
 records.set(longTopic.id,longTopic);btn('重新读取').click();await wait(()=>topicButton(longTopic.id));topicButton(longTopic.id).click();
 await wait(()=>card('long.r59'),'long topic did not open at its end');
 const timeline=document.querySelector('[data-stardust-timeline]'),scroller=timeline.matches('[data-virtuoso-scroller]')?timeline:timeline.querySelector('[data-virtuoso-scroller]');
 const atBottom=()=>scroller.scrollHeight-scroller.scrollTop-scroller.clientHeight<4;await wait(atBottom,'long topic did not open at the bottom');
 const renderedSteps=document.querySelectorAll('[data-stardust-exchange-id]').length;assert(renderedSteps>0&&renderedSteps<40&&!article('long.0'),'virtualized list rendered '+renderedSteps+' of 60 steps');
 const tail=longTopic.exchanges[59],tailAnswer=tail.responses[0];
 await advance(longTopic,tail,tailAnswer,'running','line\\n'.repeat(40)+'end of stream');await wait(()=>card(tailAnswer.id)?.textContent.includes('end of stream'));await wait(atBottom,'streaming at the bottom did not follow');
 // Scroll up, then wait until newly shown steps are measured and the position settles.
 scroller.scrollTop=Math.max(0,scroller.scrollHeight-scroller.clientHeight-1500);
 let held=-1;for(let i=0,same=0;i<150&&same<5;i++){await pause();if(scroller.scrollTop===held)same++;else{same=0;held=scroller.scrollTop}}
 assert(!atBottom(),'scrolling up did not leave the bottom');
 await advance(longTopic,tail,tailAnswer,'running','line\\n'.repeat(80)+'later text');for(let i=0;i<10;i++)await pause();
 assert(Math.abs(scroller.scrollTop-held)<4&&!atBottom(),'streaming moved a scrolled-up reader from '+held+' to '+scroller.scrollTop);
 // Leaving chat hides it; returning restores the reader's step, or the end.
 const anchor=Array.from(scroller.querySelectorAll('[data-stardust-exchange-id]')).find(e=>e.getBoundingClientRect().bottom>scroller.getBoundingClientRect().top+8)?.dataset.stardustExchangeId;
 await go('home');await go('chat');await wait(()=>scroller.clientHeight>0&&article(anchor)&&!atBottom(),'returning to chat lost the scrolled-up step');
 // Let the restore settle, then scroll to the end; newly measured steps can grow the list meanwhile.
 for(let i=0;i<10;i++)await pause();await wait(()=>{scroller.scrollTop=scroller.scrollHeight;return atBottom()},'could not scroll to the end');for(let i=0;i<5;i++)await pause();
 await go('home');await go('chat');await wait(()=>scroller.clientHeight>0&&atBottom(),'returning to chat lost the end of the conversation');
 btn('停止全部').click();await wait(()=>tailAnswer.status==='cancelled');
 // @ in the composer picks the models of the next turn; chips and the panel share them.
 topicButton(tree.id).click();await wait(()=>topicButton(tree.id)?.getAttribute('aria-current')==='page'&&field('聊天消息')&&!field('聊天消息').disabled);
 const chips=()=>Array.from(document.querySelectorAll('[data-stardust-turn-model]')).map(e=>JSON.parse(e.dataset.stardustTurnModel).join('/'));
 const mentionList=()=>document.querySelector('#stardust-chat-turn-models');
 const option=(provider,model)=>Array.from(document.querySelectorAll('[data-stardust-model-option]')).find(e=>e.dataset.stardustModelOption===JSON.stringify([provider,model]));
 const press=async key=>{field('聊天消息').dispatchEvent(new KeyboardEvent('keydown',{key,bubbles:true,cancelable:true}));await pause()};
 await wait(()=>canonical(chips())===canonical(['Alpha/a','Beta/b']),'turn models not shown as chips');
 uiRoot().querySelector('[aria-label="移除本轮模型 a"]').click();await wait(()=>canonical(chips())===canonical(['Beta/b']));
 await input('聊天消息','compare @be');await wait(()=>mentionList()&&option('Beta','translate'),'typing @ did not open the model list');
 assert(!option('Alpha','a')&&option('Beta','b').dataset.disabled==='true','the list did not filter or allowed a duplicate');
 await wait(()=>option('Beta','translate').dataset.selected==='true');await press('ArrowDown');await wait(()=>option('Beta','d').dataset.selected==='true','arrow keys did not move the choice');
 await press('Enter');await wait(()=>canonical(chips())===canonical(['Beta/b','Beta/d'])&&!mentionList()&&field('聊天消息').value==='compare ','Enter did not add the model and remove the @ text');
 await input('聊天消息','compare @tr');await wait(()=>mentionList());await press('Escape');await wait(()=>!mentionList()&&field('聊天消息').value==='compare @tr','Escape did not close the list and keep the text');
 await input('聊天消息','compare @tra');await pause();assert(!mentionList(),'a dismissed mention reopened while typing');
 await input('聊天消息','compare ');uiRoot().querySelector('[aria-label="选择本轮模型"]').click();await wait(()=>mentionList()&&field('聊天消息').value==='compare @','the @ button did not start a mention');
 option('Alpha','c').click();await wait(()=>canonical(chips())===canonical(['Beta/b','Beta/d','Alpha/c'])&&field('聊天消息').value==='compare ','clicking a model did not add it');
 await input('聊天消息','compare @a');await wait(()=>option('Alpha','a')?.dataset.selected==='true');await press('Enter');await wait(()=>chips().length===4);
 await input('聊天消息','compare @');await wait(()=>mentionList());assert(Array.from(document.querySelectorAll('[data-stardust-model-option]')).every(e=>e.dataset.disabled==='true')&&uiRoot().querySelector('[aria-label="选择本轮模型"]').disabled,'a fifth model was allowed');
 await press('Escape');assert(document.querySelectorAll('[data-stardust-model-set="stardust-chat-model"] [role="combobox"]').length===4,'the panel picker did not follow the chips');
 await input('聊天消息','compare four');btn('发送').click();await wait(()=>tree.exchanges.at(-1).input==='compare four'&&!field('聊天消息').disabled);
 assert(canonical(sendCalls().at(-1).payload.models.map(r=>r.provider+'/'+r.model))===canonical(['Beta/b','Beta/d','Alpha/c','Alpha/a']),'the send did not carry the chips in order');
 btn('停止全部').click();await wait(()=>tree.exchanges.at(-1).responses.every(r=>r.status==='cancelled'));
 checks.push('@ opens a filtered model list; arrows and Enter add a model, Escape keeps the text, the button starts a mention, four is the limit and the send carries the chips in order');

 // Ctrl+K opens the palette: modules, topics and message hits; a hit opens its branch, scrolled to and marked.
 const palette=()=>document.querySelector('[aria-label="命令面板搜索"]');
 const openPalette=async()=>{window.dispatchEvent(new KeyboardEvent('keydown',{key:'k',ctrlKey:true,bubbles:true,cancelable:true}));await wait(()=>palette(),'Ctrl+K did not open the palette')};
 const paletteQuery=async text=>{const e=palette();Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,text);e.dispatchEvent(new Event('input',{bubbles:true}));await pause()};
 const paletteItem=(kind,id)=>document.querySelector('[data-stardust-palette-'+kind+'="'+id+'"]');
 await openPalette();await paletteQuery('翻译');await wait(()=>paletteItem('module','translation'));paletteItem('module','translation').click();
 await wait(()=>!palette()&&document.querySelector('[data-stardust-workspace="translation"]'),'a module item did not navigate');
 await openPalette();await paletteQuery('tree root edited');await wait(()=>paletteItem('hit',editedStep.id),'message search found no hit');paletteItem('hit',editedStep.id).click();
 await wait(()=>document.querySelector('[data-stardust-workspace="chat"]')&&topicButton(tree.id)?.getAttribute('aria-current')==='page'&&article(editedStep.id)?.closest('[data-stardust-marked="true"]'),'a hit on another branch did not open marked');
 assert(commands.filter(c=>c.payload.action==='stardust_chat_select_branch').at(-1).payload.exchange_id===editedStep.id&&tree.selectedRootId===editedStep.id,'opening a hit did not switch to its branch');
 await openPalette();await paletteQuery('long input 7');await wait(()=>paletteItem('hit','long.7'));paletteItem('hit','long.7').click();
 await wait(()=>{const a=article('long.7'),box=document.querySelector('[data-stardust-timeline]')?.getBoundingClientRect(),own=a?.getBoundingClientRect();return topicButton(longTopic.id)?.getAttribute('aria-current')==='page'&&a?.closest('[data-stardust-marked="true"]')&&own&&own.bottom>box.top&&own.top<box.bottom},'a hit deep in a long topic was not scrolled to');
 await openPalette();palette().dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await wait(()=>!palette()&&document.querySelector('[data-stardust-workspace="chat"]'),'Escape did not just close the palette');
 assert(uiRoot().querySelector('[data-stardust-palette-open]')||document.querySelector('[data-stardust-palette-open]'),'palette button missing');
 checks.push('Ctrl+K palette navigates to modules, opens a hit on another branch marked, scrolls to a hit deep in a long topic and closes with Escape');

 // Reported token usage shows on its answer; shortcuts act only in the shown view.
 longTopic.exchanges[7].responses[0].usage={inputTokens:1234,outputTokens:567,totalTokens:1801};longTopic.revision++;
 btn('重新读取').click();await wait(()=>card('long.r7')?.querySelector('[data-stardust-usage]')?.textContent.trim()==='↑1.2k ↓567','reported usage not shown');
 assert(card('long.r6')&&!card('long.r6').querySelector('[data-stardust-usage]'),'usage shown where none was reported');
 assert(document.querySelector('[data-stardust-shortcuts]')===null,'shortcut list rendered outside the palette');
 const shortcut=init=>(document.activeElement??document.body).dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,cancelable:true,...init}));
 field('聊天消息').blur();shortcut({key:'Escape',code:'Escape',shiftKey:true});await wait(()=>document.activeElement===field('聊天消息'),'Shift+Esc did not focus the composer');
 const beforeKeyed=records.size;shortcut({key:'O',code:'KeyO',ctrlKey:true,shiftKey:true});
 await wait(()=>records.size===beforeKeyed+1&&field('聊天消息')&&!field('聊天消息').disabled,'Ctrl+Shift+O did not create a topic');
 const keyed=Array.from(records.values()).at(-1);await wait(()=>topicButton(keyed.id)?.getAttribute('aria-current')==='page');assert(keyed.purpose==='chat','the shortcut created the wrong kind of topic');
 uiRoot().querySelector('[aria-label="移除本轮模型 b"]').click();await wait(()=>canonical(chips())===canonical(['Alpha/a']));
 await input('聊天消息','shortcut turn');btn('发送').click();await wait(()=>keyed.exchanges.length===1&&!field('聊天消息').disabled);
 const keyedStep=keyed.exchanges[0];await advance(keyed,keyedStep,keyedStep.responses[0],'completed','first answer');await wait(()=>card(keyedStep.responses[0].id)?.dataset.responseStatus==='completed');
 shortcut({key:'r',code:'KeyR',altKey:true});await wait(()=>keyedStep.responses.length===2,'Alt+R did not regenerate');
 const again=commands.filter(c=>c.payload.action==='stardust_chat_regenerate').at(-1).payload;assert(again.exchange_id===keyedStep.id&&again.route.model==='a','Alt+R regenerated another answer');
 await wait(()=>card(keyedStep.responses[1].id));shortcut({key:'Escape',code:'Escape'});
 await wait(()=>keyedStep.responses[1].status==='cancelled'&&document.querySelector('[data-stardust-workspace="chat"]'),'Esc did not stop the answer, or left the view');
 await go('home');const hiddenCount=records.size;window.dispatchEvent(new KeyboardEvent('keydown',{key:'O',code:'KeyO',ctrlKey:true,shiftKey:true,bubbles:true,cancelable:true}));await pause();await pause();
 assert(records.size===hiddenCount,'a hidden chat view acted on a shortcut');await go('chat');await wait(()=>field('聊天消息')&&!field('聊天消息').disabled);
 checks.push('reported token usage shows on its answer only; Shift+Esc, Ctrl+Shift+O, Alt+R and Esc act in the shown view and a hidden view ignores them');

 // Stored tool calls show as collapsed cards above the answer text.
 const shownAnswer=keyedStep.responses[1];shownAnswer.toolCalls=[
  {id:'tool.1',callId:'c1',name:'capability.stardust_web_search',arguments:'{"query":"elaina"}',status:'completed',result:'three results',error:null,seq:1,createdAt:stamp()},
  {id:'tool.2',callId:'c2',name:'capability.stardust_read_webpage',arguments:'{"url":"https://example.invalid"}',status:'failed',result:'',error:'blocked host',seq:1,createdAt:stamp()}];
 keyed.revision++;btn('重新读取').click();
 await wait(()=>card(shownAnswer.id)?.querySelectorAll('[data-stardust-tool-call]').length===2,'stored tool calls not shown');
 const toolCards=Array.from(card(shownAnswer.id).querySelectorAll('[data-stardust-tool-call]'));
 assert(toolCards[0].dataset.toolStatus==='completed'&&toolCards[0].textContent.includes('搜索网页')&&toolCards[0].textContent.includes('"query": "elaina"')&&toolCards[0].textContent.includes('three results'),'tool card lost its name, arguments or result');
 assert(toolCards[1].dataset.toolStatus==='failed'&&toolCards[1].textContent.includes('blocked host')&&!toolCards[0].open,'failed call or collapsed state wrong');
 checks.push('stored tool calls render collapsed with name, status, readable arguments and result or error');
 // Live tool events add and settle a call in place, without re-reading the topic.
 const toolEvent=(call,revision)=>({id:'event.'+(++serial),source:'service.stardust.chat',target:'ui.frontend',correlation_id:keyedStep.id,status:'delta',payload:{owner:'stardust',workspace:'chat',event:'chat_tool_call',topic_id:keyed.id,exchange_id:keyedStep.id,response_id:shownAnswer.id,tool_call:call,revision}});
 const liveCall={id:'tool.3',callId:'c3',name:'capability.stardust_time',arguments:'{}',status:'running',result:'',error:null,seq:0,createdAt:stamp()},readsBefore=commands.length;
 await emit('object-event',toolEvent(liveCall,keyed.revision+1));
 await wait(()=>card(shownAnswer.id)?.querySelector('[data-stardust-tool-call="tool.3"]')?.dataset.toolStatus==='running','a live tool call was not shown');
 await emit('object-event',toolEvent({...liveCall,status:'completed',result:'noon',seq:1},keyed.revision+2));
 await wait(()=>card(shownAnswer.id).querySelector('[data-stardust-tool-call="tool.3"]').dataset.toolStatus==='completed','a settled tool call was not shown');
 await emit('object-event',toolEvent(liveCall,keyed.revision+3));await pause();
 assert(card(shownAnswer.id).querySelector('[data-stardust-tool-call="tool.3"]').dataset.toolStatus==='completed'&&card(shownAnswer.id).querySelector('[data-stardust-tool-call="tool.3"]').textContent.includes('读取当前时间'),'an older call version replaced a newer one');
 assert(!commands.slice(readsBefore).some(c=>c.payload.scope==='stardust_chat_topic'),'a tool event re-read the topic');
 checks.push('live tool events add and settle a call card in place without re-reading the topic');
 // A call waiting for approval offers the decisions; choosing sends exactly one.
 const waitingCall={...liveCall,id:'tool.4',callId:'c4',name:'capability.plugin.echo.run',status:'pending_approval',seq:1};
 await emit('object-event',toolEvent(waitingCall,keyed.revision+4));
 await wait(()=>card(shownAnswer.id)?.querySelector('[data-stardust-tool-approval="tool.4"]'),'a waiting call offered no decisions');
 const approval=card(shownAnswer.id).querySelector('[data-stardust-tool-approval="tool.4"]');
 assert(approval.getAttribute('aria-label')==='审批 Echo'&&card(shownAnswer.id).querySelector('[data-stardust-tool-call="tool.4"]').textContent.includes('Echo'),'a waiting plugin call does not show its catalog name');
 assert(['允许一次','总是允许','拒绝'].every(text=>btn(text,approval)),'a decision button is missing');
 btn('允许一次',approval).click();await wait(()=>decisions.length===1,'the decision was not sent');
 assert(canonical(decisions[0])===canonical({action:'stardust_chat_tool_decision',topic_id:keyed.id,response_id:shownAnswer.id,tool_id:'tool.4',decision:'once'}),'the decision payload is wrong');
 await emit('object-event',toolEvent({...waitingCall,status:'running',seq:2},keyed.revision+5));
 await wait(()=>!card(shownAnswer.id).querySelector('[data-stardust-tool-approval="tool.4"]'),'decisions stayed after the call resumed');
 checks.push('a call waiting for approval offers once, always and deny, and sends one decision');
 checks.push('returning to a hidden chat restores the end or the step the reader was on','comparison choice collapses to the chosen answer with a version switcher','regeneration streams as the shown answer and the next turn continues it','edit at the root branches beside the input and the version switcher restores the earlier branch','deleting an input or an answer asks first and hands selection to the newest sibling','a 60-step history renders a bounded window, opens at its end, follows streaming at the bottom and keeps a scrolled-up position');

 await go('translation');await wait(()=>btn('创建翻译记录'));btn('新翻译').click();await wait(()=>field('翻译原文'));
 const translation=Array.from(records.values()).find(t=>t.purpose==='translation');assert(translation.settings.models.length===1&&translation.settings.models[0].model==='translate'&&translation.settings.systemPrompt==='','translation inherited chat/chapter prompt or model');
 document.querySelector('[data-stardust-request-options]').open=true;await chooseLanguage('源语言','en');await chooseLanguage('目标语言','ja');
 await input('翻译原文','  Hello\\nWorld  ');btn('翻译').click();await wait(()=>translation.exchanges.length===1&&!field('翻译原文').disabled);
 const translated=latest(translation),send=sendCalls()[sendCalls().length-1].payload;assert(send.input==='  Hello\\nWorld  '&&send.models[0].model==='translate'&&send.languages.sourceLanguage==='en'&&send.languages.targetLanguage==='ja','translation wire changed original or languages');
 await advance(translation,translated,translated.responses[0],'completed','こんにちは\\n世界');await wait(()=>card(translated.responses[0].id)?.textContent.includes('こんにちは'));
 assert(document.querySelector('[data-stardust-exchange-id="'+translated.id+'"]').textContent.includes('英语 → 日语'),'translation exchange language record missing');
 window.remountWorkbench();await go('translation');await wait(()=>card(translated.responses[0].id)?.dataset.responseStatus==='completed');assert(field('目标语言').dataset.value==='ja'&&field('源语言').dataset.value==='en','translation language readback lost');
 assert(commands.every(c=>!c.payload.action||c.payload.action.startsWith('stardust_chat_')||c.payload.action==='save_stardust_config'||c.payload.action==='stardust_choose_output_directory'),'unrelated owner mutation');
 checks.push('translation raw text, independent model/prompt, languages and persisted result');

 // Export commands identify authoritative durable records, never rendered UI text.
 await go('chat');await wait(()=>topicButton(first.id));topicButton(first.id).click();await wait(()=>card(background.responses[0].id)&&!field('聊天消息').disabled);
 for(const format of ['markdown','json','html']){await chooseLanguage('话题导出格式',format);const before=exports.length;btn('导出话题').click();await wait(()=>exports.length===before+1&&document.body.textContent.includes('已保存：'));assert(exports.at(-1).topicId===first.id&&exports.at(-1).revision===first.revision&&exports.at(-1).format===format,'authoritative export source lost');}
 assert(downloads.length===0,'native save also downloaded');
 exportMode='cancelled';btn('导出话题').click();await wait(()=>document.body.textContent.includes('已取消导出。'));assert(downloads.length===0,'native cancel triggered download');
 exportMode='error';btn('导出话题').click();await wait(()=>document.body.textContent.includes('native conversation export failed')&&!btn('导出话题').disabled);assert(downloads.length===0,'native failure triggered fallback');
 exportMode='saved';holdExport=true;btn('导出话题').click();await wait(()=>exportRelease);assert(close().disabled,'export did not protect native close');await go('home');await pause();assert(document.querySelector('[data-stardust-chat-workspace="chat"]'),'pending export navigated away');exportRelease();exportRelease=null;await wait(()=>!close().disabled&&btn('导出话题')&&!btn('导出话题').disabled);
 holdExport=true;btn('导出话题').click();await wait(()=>exportRelease);const oldExportRelease=exportRelease;exportRelease=null;window.remountWorkbench();await go('chat');await wait(()=>topicButton(first.id));topicButton(first.id).click();await wait(()=>card(background.responses[0].id)&&!field('聊天消息').disabled);holdExport=true;btn('导出话题').click();await wait(()=>exportRelease);const freshExportRelease=exportRelease;exportRelease=null;oldExportRelease();await pause();await pause();assert(close().disabled,'old export finally cleared new close guard');freshExportRelease();await wait(()=>!close().disabled&&btn('导出话题')&&!btn('导出话题').disabled);
 for(const format of ['markdown','json','html']){await chooseLanguage('话题导出格式',format);exportMode='unsupported';const before=downloads.length;btn('导出话题').click();await wait(()=>downloads.length===before+1&&document.body.textContent.includes('已发起浏览器下载：'));assert(canonical(Array.from(downloads.at(-1).blob.fixtureBytes??[]))===canonical(Array.from(exportBytes(first))),'browser export bytes came from preview');assert(downloads.at(-1).filename.endsWith('.'+({markdown:'md',json:'json',html:'html'}[format])),'export format filename wrong');}
 for(const mode of ['wrong-source','wrong-revision']){exportMode=mode;const before=downloads.length;btn('导出话题').click();await wait(()=>document.body.textContent.includes('导出来源或版本不匹配')&&!btn('导出话题').disabled);assert(downloads.length===before,'mismatched export created download');}
 exportMode='saved';checks.push('three native export formats bind authoritative source revision','native export cancel/error never starts browser fallback','pending export protects close/navigation','old export completion cannot clear new mount operation guard','browser fallback downloads exact authoritative bytes in all formats','wrong source/revision rejected before browser download');

 // Named workspace settings are durable metadata. Existing conversations retain
 // their original settings and memberships across preference edits/removal.
 document.querySelector('[data-stardust-chat-settings]').open=true;await input('助手名称','研究与摘录');await input('助手系统提示词','  workspace prompt <literal>  ');await input('聊天上下文消息上限','18');
 const defaultsPicker=document.querySelector('[data-stardust-model-set="stardust-assistant-default-model"]');defaultsPicker.querySelector('[aria-label="移除模型 2"]').click();await pause();await choose('stardust-assistant-default-model-0',['Beta','b']);
 await chooseLanguage('聊天内容格式','plain');await input('聊天字体大小','20');await chooseLanguage('聊天字体','mono');await input('聊天行距','1.9');await chooseLanguage('聊天内容宽度','full');
 for(const label of ['数学公式','代码高亮','代码自动换行','代码行号']){const element=field(label);const enabled=['代码自动换行','代码行号'].includes(label);if(isChecked(element)!==enabled)element.click();await pause()}
 assert(!document.querySelector('[data-name="stardust-assistant-search-model"]'),'the search route showed without web search');
 assert(field('聊天工具 Echo')?.closest('label').textContent.includes('调用前需要批准'),'a plugin tool or its approval mark is missing');
 assert(document.querySelector('[data-stardust-tool-section="MCP · Files"]')?.querySelector('[aria-label="聊天工具 Read file"]'),'MCP tools are not grouped under their server');
 const hubSection=document.querySelector('[data-stardust-tool-section="编码中枢"]');
 assert(hubSection?.querySelector('[aria-label="聊天工具 新建编码任务"]')?.closest('label').textContent.includes('调用前需要批准')&&!hubSection.querySelector('[aria-label="聊天工具 列出编码任务"]').closest('label').textContent.includes('调用前需要批准')&&hubSection.textContent.includes('总是允许'),'hub tools are not grouped with their approval marks and warning');
 await wait(()=>document.querySelector('[data-stardust-assistant-grants]')?.textContent.includes('Echo'),'granted tools are not listed');
 btn('撤销',document.querySelector('[data-stardust-assistant-grants]')).click();
 await wait(()=>!document.querySelector('[data-stardust-assistant-grants]')&&commands.some(c=>c.payload.action==='stardust_assistant_tool_revoke'&&c.payload.assistant_id==='default'&&c.payload.tool==='capability.plugin.echo.run'),'revoking a grant failed');
 for(const label of ['聊天工具 Echo','聊天工具 搜索网页','聊天工具 读取当前时间']){field(label).click();await pause()}
 await choose('stardust-assistant-search-model',['Alpha','a']);await input('每次回答最多调用工具次数','5');
 btn('选择文件夹').click();await wait(()=>field('聊天导出目录').value==='/fixture/chat-exports');btn('新建助手').click();await wait(()=>chatCatalog().assistants.length===2&&field('助手').dataset.value===chatCatalog().selectedId&&!close().disabled);
 const named=chatCatalog().assistants.find(w=>w.id!=='default'),oldSettings=copy(first.settings);assert(named&&named.name==='研究与摘录'&&named.settings.models.length===1&&named.settings.models[0].model==='b'&&named.outputDirectory==='/fixture/chat-exports','named preference data missing');
 assert(canonical(named.settings.tools)===canonical(['capability.stardust_time','capability.stardust_web_search','capability.plugin.echo.run'])&&named.settings.searchRoute?.provider==='Alpha'&&named.settings.searchRoute?.model==='a'&&named.settings.maxToolCalls===5,'assistant tools, search route or call limit not saved in catalog order');assert(!topicButton(first.id)&&!topicButton(fresh.id),'other workspace conversations visible');
 btn('新话题').click();await wait(()=>Array.from(records.values()).some(t=>t.assistantId===named.id)&&field('聊天消息')&&!field('聊天消息').disabled);const namedThread=Array.from(records.values()).find(t=>t.assistantId===named.id);
 assert(canonical(namedThread.settings)===canonical(named.settings)&&namedThread.assistantId===named.id,'new conversation did not capture workspace defaults');const createCommand=commands.filter(c=>c.payload.action==='stardust_chat_create').at(-1).payload;assert(createCommand.assistant_id===named.id&&createCommand.assistant_revision===named.revision&&!Object.hasOwn(createCommand,'settings'),'workspace create payload not bound');
 // The composer narrows the next sends to some of the topic's tools.
 const turnTool=id=>document.querySelector('[data-stardust-turn-tool="'+id+'"]');
 await wait(()=>turnTool('capability.stardust_web_search'),'the turn tools are not shown');
 assert(['capability.stardust_time','capability.stardust_web_search','capability.plugin.echo.run'].every(id=>turnTool(id)?.getAttribute('aria-pressed')==='true')&&turnTool('capability.stardust_web_search').textContent==='搜索网页','turn tools or their default state are wrong');
 turnTool('capability.stardust_web_search').click();await wait(()=>turnTool('capability.stardust_web_search').getAttribute('aria-pressed')==='false');
 await input('聊天消息','**exact raw** <tag>');btn('发送').click();await wait(()=>namedThread.exchanges.length===1&&!field('聊天消息').disabled);const namedExchange=latest(namedThread);
 assert(canonical(commands.filter(c=>c.payload.action==='stardust_chat_send').at(-1).payload.tools)===canonical(['capability.stardust_time','capability.plugin.echo.run'])&&canonical(namedExchange.tools)===canonical(['capability.stardust_time','capability.plugin.echo.run']),'the turn choice was not sent');
 assert(turnTool('capability.stardust_web_search').getAttribute('aria-pressed')==='false','the turn choice did not stay for the following sends');
 turnTool('capability.stardust_web_search').click();await wait(()=>turnTool('capability.stardust_web_search').getAttribute('aria-pressed')==='true');
 checks.push('composer chips narrow the next sends to chosen tools, and all on sends no choice');assert(namedExchange.responses.length===1&&namedExchange.responses[0].route.provider==='Beta','workspace default route lost');
 await advance(namedThread,namedExchange,namedExchange.responses[0],'completed','**literal reply** <tag>');await wait(()=>card(namedExchange.responses[0].id)?.dataset.responseStatus==='completed');const rendered=card(namedExchange.responses[0].id).querySelector('[data-stardust-message-format]');assert(rendered.dataset.stardustMessageFormat==='plain'&&rendered.textContent==='**literal reply** <tag>'&&!rendered.querySelector('strong'),'workspace render mode not applied');assert(getComputedStyle(rendered).fontSize==='20px'&&getComputedStyle(rendered).lineHeight==='38px'&&document.querySelector('[data-stardust-chat-width]').dataset.stardustChatWidth==='full','workspace display styles not applied');
 window.remountWorkbench();await go('chat');await wait(()=>field('助手')?.dataset.value===named.id&&card(namedExchange.responses[0].id));assert(field('聊天内容格式').dataset.value==='plain'&&field('聊天字体大小').value==='20'&&field('聊天字体').dataset.value==='mono'&&field('聊天导出目录').value==='/fixture/chat-exports','workspace preferences not retained after remount');
 // The palette opens a topic of another assistant, switching assistants both ways.
 await openPalette();await paletteQuery(first.title);await wait(()=>paletteItem('topic',first.id));paletteItem('topic',first.id).click();
 await wait(()=>field('助手')?.dataset.value==='default'&&topicButton(first.id)?.getAttribute('aria-current')==='page'&&!field('聊天消息').disabled,'a topic of another assistant did not open');
 await openPalette();await paletteQuery(namedThread.title);await wait(()=>paletteItem('topic',namedThread.id));paletteItem('topic',namedThread.id).click();
 await wait(()=>field('助手')?.dataset.value===named.id&&topicButton(namedThread.id)?.getAttribute('aria-current')==='page'&&!field('聊天消息').disabled,'returning to the named assistant from the palette failed');
 checks.push('the palette opens topics of other assistants and switches back');
 checks.push('assistant settings choose built-in tools in catalog order, a search route only with web search, and a call limit');
 checks.push('assistant settings list plugin tools with their approval mark, group hub and MCP tools and revoke a granted tool','tool cards and approval prompts use catalog names');
 checks.push('named workspace model/prompt/context/display/output directory persist','new topic captures explicit workspace ID/revision/settings','membership filters and actual plain typography apply','named workspace survives real App remount');

 await input('聊天消息','background in named');btn('发送').click();await wait(()=>namedThread.exchanges.length===2&&!field('聊天消息').disabled);
 assert(!Object.hasOwn(commands.filter(c=>c.payload.action==='stardust_chat_send').at(-1).payload,'tools'),'all tools on still sent a choice');const namedBackground=latest(namedThread),cancelBaseline=cancelCalls().length,backgroundBefore=copy(namedBackground);
 document.querySelector('[data-stardust-chat-settings]').open=true;await input('助手名称','研究区已保存');holdWorkspace=true;btn('保存助手设置').click();await wait(()=>workspaceRelease);assert(close().disabled,'pending preference CAS did not protect native close');await go('home');await pause();assert(document.querySelector('[data-stardust-chat-workspace="chat"]')&&field('助手').disabled,'pending preferences allowed an assistant switch');workspaceRelease();workspaceRelease=null;await wait(()=>!close().disabled&&field('助手名称').value==='研究区已保存');
 // Chat stays alive in the background while another view is shown; return to it.
 await go('chat');await wait(()=>document.querySelector('[data-stardust-workspace="chat"]')&&field('助手')&&!field('助手').disabled);assert(canonical(namedBackground)===canonical(backgroundBefore)&&cancelCalls().length===cancelBaseline&&canonical(first.settings)===canonical(oldSettings),'preferences mutated active or existing journal');
 await chooseLanguage('助手','default');await wait(()=>topicButton(first.id)&&!topicButton(namedThread.id));assert(active(namedBackground.responses[0])&&cancelCalls().length===cancelBaseline,'workspace switch cancelled hidden background answer');await advance(namedThread,namedBackground,namedBackground.responses[0],'completed','completed while hidden');await pause();assert(!card(namedBackground.responses[0].id),'hidden workspace event rendered in default');await chooseLanguage('助手',named.id);await wait(()=>card(namedBackground.responses[0].id)?.dataset.responseStatus==='completed');
 checks.push('preference CAS protects close/navigation and leaves active journals untouched','workspace switch preserves background answer and identity filtering');

 document.querySelector('[data-stardust-chat-settings]').open=true;await input('助手名称','keep failed draft');saved.stardust.workbench.chatWorkspaces.revision++;btn('保存助手设置').click();await wait(()=>document.body.textContent.includes('stale chat workspace revision')&&!close().disabled);assert(field('助手名称').value==='keep failed draft','CAS failure discarded preference draft');btn('重新读取').click();await wait(()=>!field('助手').disabled);directoryMode='cancelled';btn('选择文件夹').click();await wait(()=>document.body.textContent.includes('已取消选择文件夹。'));assert(field('聊天导出目录').value==='/fixture/chat-exports','directory cancel erased setting');directoryMode='selected';
 btn('移除助手').click();await wait(()=>btn('确认移除助手'));btn('确认移除助手').click();await wait(()=>chatCatalog().assistants.length===1&&field('助手').dataset.value==='default'&&topicButton(namedThread.id));assert(records.has(namedThread.id)&&namedThread.assistantId===named.id&&namedBackground.responses[0].status==='completed','removing preferences deleted or changed journal');
 assert(saved.stardust.workbench.chat.systemPrompt==='new independent chat prompt'&&saved.stardust.workbench.translation.targetLanguage==='ja'&&canonical(unrelated)===canonical({companion:saved.companion,reason_primary:saved.reason_primary,traveler:saved.traveler,chapter:{modelPrimary:saved.stardust.modelPrimary,persona:saved.stardust.persona,promptPresets:saved.stardust.promptPresets}}),'workspace mutation leaked into global defaults or owners');
 checks.push('stale CAS preserves editable draft','directory cancel preserves persisted output hint','removing preferences retains orphan histories under default','workspace edits preserve independent defaults and other owners');
 document.querySelector('[data-stardust-chat-settings]').open=true;await wait(()=>document.querySelector('[data-stardust-assistant-preset="conductor"]'),'the conductor preset is not offered');
 const defaultModels=copy(chatCatalog().assistants.find(w=>w.id==='default').settings.models);
 document.querySelector('[data-stardust-assistant-preset="conductor"]').click();await wait(()=>chatCatalog().assistants.length===2&&!close().disabled,'the conductor assistant was not created');
 const conductor=chatCatalog().assistants.find(w=>w.id!=='default');
 assert(conductor.name==='编码指挥'&&conductor.settings.systemPrompt==='CONDUCTOR PROMPT'&&canonical(conductor.settings.tools)===canonical(conductorPreset.tools)&&conductor.settings.maxToolCalls===16&&canonical(conductor.settings.models)===canonical(defaultModels)&&chatCatalog().selectedId===conductor.id,'the conductor assistant lost its preset or the current models');
 checks.push('the conductor preset creates an assistant with its prompt, hub tools, call limit and the current models');
 const evidence=document.createElement('pre');evidence.id='evidence';evidence.textContent=JSON.stringify({passed:true,threadCount:records.size,sends:sendCalls().length,cancels:cancelCalls().length,layout,checks});document.body.append(evidence);
})().catch(error=>{const evidence=document.createElement('pre');evidence.id='evidence';evidence.textContent=JSON.stringify({passed:false,error:String(error),renderedAnswers:Array.from(document.querySelectorAll('[data-stardust-response-id]')).map(c=>c.dataset.stardustResponseId+':'+c.dataset.responseStatus),renderedSteps:Array.from(document.querySelectorAll('[data-stardust-exchange-id]')).map(e=>e.dataset.stardustExchangeId),workspace:document.querySelector('[data-stardust-workspace]')?.dataset.stardustWorkspace,status:document.querySelector('[data-stardust-chat-workspace] [role="status"]')?.textContent,lastSend:sendCalls().at(-1)?.payload,malformedAccepted,translationRecords:Array.from(records.values()).filter(t=>t.purpose==='translation'),checks});document.body.append(evidence)});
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
  // Real time rather than virtual time: the virtualized timeline measures
  // itself in animation frames, which fast-forwarded timers would outrun.
  const browser = await launchTestBrowser();
  let result;
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 1000 } });
    const pageErrors = [];
    page.on("pageerror", (error) => pageErrors.push(String(error)));
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    const evidence = await page.waitForSelector("#evidence", { state: "attached", timeout: 120000 }).catch(() => null);
    if (!evidence) throw new Error("No rendered chat evidence: " + pageErrors.slice(0, 5).join("\n"));
    result = JSON.parse(await evidence.textContent());
    if (!result.passed && pageErrors.length) result.pageErrors = pageErrors.slice(0, 5);
  } finally {
    await browser.close();
  }
  console.log(JSON.stringify({ ...result, productionCss: cssName, productionStyles: cssNames }, null, 2));
  if (!result.passed) throw new Error(result.error);
} finally {
  if (server) await new Promise((done) => server.close(done));
  try { rmSync(fixture, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 }); } catch {}
}
