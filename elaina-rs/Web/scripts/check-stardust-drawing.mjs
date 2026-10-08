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
const fixture = mkdtempSync(join(tmpdir(), "elaina-stardust-drawing-"));
const profile = mkdtempSync(join(tmpdir(), "elaina-stardust-drawing-browser-"));
const source = (file) => JSON.stringify(join(web, "src", file).replaceAll("\\", "/"));
const browser = process.env.ELAINA_TEST_BROWSER || (process.platform === "win32"
  ? join(process.env["ProgramFiles(x86)"], "Microsoft/Edge/Application/msedge.exe") : "chromium");
const assets = join(web, "dist/assets");
const cssName = readFileSync(join(web, "dist/index.html"), "utf8").match(/<link[^>]+href="\/assets\/([^"/]+\.css)"/)?.[1];
if (!cssName) throw new Error("Build the production Web CSS before running the rendered drawing test");
const cssNames = [cssName, ...readdirSync(assets).filter((name) => name.endsWith(".css") && name !== cssName).sort()];
const css = cssNames.map((name) => readFileSync(join(assets, name), "utf8")).join("\n");
writeFileSync(join(fixture, "index.html"), `<html><head><meta charset="utf-8"><link rel="stylesheet" href="/production.css"><script>
window.__ELAINA_WINDOW_ID__='platform';
window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'platform'},currentWebview:{label:'platform'}},invoke:async()=>{throw Error('unexpected early native call')},transformCallback:()=>1,unregisterCallback:()=>{}};
</script></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>`);
writeFileSync(join(fixture, "entry.tsx"), `
import React,{useState}from'react';import{createRoot}from'react-dom/client';
import App from ${source("App.tsx")};import{modelCatalogSourceId}from ${source("Service/settings/modelCatalogState.ts")};
import {DEFAULT_STARDUST_CHAT_DISPLAY} from ${source("Service/stardustWorkspaceTypes.ts")};
const copy=v=>structuredClone(v),assert=(v,m)=>{if(!v)throw Error(m)},pause=()=>new Promise(r=>setTimeout(r,20));
const wait=async(fn,message='condition timeout')=>{await pause();for(let i=0;i<180;i++){if(fn())return;await pause()}throw Error(message+' '+String(fn))};
const selectTrigger=target=>typeof target==='string'?Array.from(document.querySelectorAll('[data-name="'+target+'"],[role="combobox"][aria-label="'+target+'"]')).find(e=>!e.closest('[hidden]'))??null:target;
const optionsOf=async target=>{const t=selectTrigger(target);if(!t||t.disabled)return[];if(t.dataset.state!=='open'){t.click();await pause()}const list=Array.from(document.querySelectorAll('[role="option"]')).map(o=>({value:o.dataset.value,disabled:o.hasAttribute('data-disabled'),text:o.textContent,textContent:o.textContent}));(document.activeElement??document.body).dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await pause();return list};
const waitOptions=async(target,test,message='option condition timeout')=>{for(let i=0;i<90;i++){if(test(await optionsOf(target)))return;await pause()}throw Error(message+' '+String(test))};
const pick=async(target,value)=>{const t=selectTrigger(target);if(!t)throw Error('missing select '+target);if(t.dataset.state!=='open')t.click();let option;for(let i=0;i<90&&!option;i++){await pause();option=Array.from(document.querySelectorAll('[role="option"]')).find(o=>o.dataset.value===value)}if(!option)throw Error('missing option '+value+' in '+target);option.click();await pause()};
const callbacks=new Map(),listeners=new Map(),jobs=new Map(),commands=[],nativeWrites=[],downloads=[],downloadBytes=[];
let saveMode='saved',saveRelease,holdSave=false,workspaceSaveRelease,holdWorkspaceSave=false,directoryMode='selected';
const NativeBlob=Blob;window.Blob=class extends NativeBlob{constructor(parts=[],options){super(parts,options);this.fixtureBytes=parts.length===1&&parts[0] instanceof Uint8Array?parts[0]:null}};const originalCreateUrl=URL.createObjectURL.bind(URL);URL.createObjectURL=blob=>{downloadBytes.push(Array.from(blob.fixtureBytes??[]));return originalCreateUrl(blob)};
document.addEventListener('click',event=>{const link=event.target.closest?.('a[download]');if(link){downloads.push({name:link.download,href:link.href});event.preventDefault()}});
let serial=0,nextId=0,clock=0,closeCalls=0,startRelease,holdStart=false,imageFail=false,imageTamper='',deleteFail=false,readRelease,holdRead=false,wrongRead=false,listRelease,holdList=false,staleCatalog=false;
const stamp=()=>new Date(Date.UTC(2026,9,2,0,0,++clock)).toISOString();
const provider={api_type:'openai_chat',base_url:'https://fixture.invalid/v1',api_key:'fixture-key',timeout_seconds:60,max_tokens:3000,temperature:0.5};
const unsupported={...provider,api_type:'anthropic',base_url:'https://unsupported.invalid'};
const saved={providers:{Alpha:provider,Beta:unsupported},companion:{session_id:'lumos',voice_thoughts:true},image_primary:{provider:'Alpha',model:'lumos-image'},reason_primary:{provider:'Alpha',model:'lumos'},
 stardust:{modelPrimary:{provider:'Alpha',model:'chapter'},persona:'chapter persona',modelBackup:null,voiceEnabled:false,director:{pace:'natural',initiative:'natural',narration:'light',perspective:'third_person',allowUserActions:false},maxBeats:4,speechLookahead:2,worldBookMaxEntries:6,worldBookMaxChars:1800,styleExampleMax:2,cardImportEnabled:true,promptPresets:{enabled:false,selectedPresetId:'',presets:[],preferCharacterPrompts:false},future:'preserve',workbench:{future:'keep',chat:{defaultModels:[{provider:'Alpha',model:'text'}],systemPrompt:'ordinary',maxContextMessages:40},translation:{defaultModels:[],sourceLanguage:'auto',targetLanguage:'zh'},drawing:{defaultModel:null,future:'keep-drawing'}}}};
const drawingCatalog=()=>saved.stardust.workbench.drawingWorkspaces??{revision:1,selectedId:'default',workspaces:[{id:'default',name:'默认绘图工作区',revision:1,defaultModel:copy(saved.stardust.workbench.drawing.defaultModel),options:{size:null,quality:null},outputDirectory:null}]};
const untouched=JSON.stringify({providers:saved.providers,companion:saved.companion,image_primary:saved.image_primary,reason_primary:saved.reason_primary,chapter:saved.stardust.modelPrimary,presets:saved.stardust.promptPresets,chat:saved.stardust.workbench.chat,translation:saved.stardust.workbench.translation});
const png='iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==';
const bytes=Uint8Array.from(atob(png),c=>c.charCodeAt(0)),hash=async()=>Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',bytes)),v=>v.toString(16).padStart(2,'0')).join('');
const makeJob=(prompt='old unfinished',route={provider:'Alpha',model:'image'},options={},workspaceId='default')=>{const time=stamp(),j={id:'drawing.'+(++serial),workspaceId,prompt,route:copy(route),options:copy(options),status:'queued',seq:0,revision:1,error:null,artifact:null,createdAt:time,updatedAt:time};jobs.set(j.id,j);return j};
const transition=(j,status,error=null,artifact=null)=>{j.status=status;j.error=error;j.artifact=artifact;j.seq++;j.revision++;j.updatedAt=stamp()};
const finish=async j=>{if(j.status==='queued')transition(j,'running');transition(j,'completed',null,{mimeType:'image/png',width:1,height:1,byteLen:bytes.length,contentHash:await hash()})};
const previous=makeJob();transition(previous,'interrupted','restart interrupted');
window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:(_event,id)=>listeners.delete(id)};
window.__TAURI_INTERNALS__.transformCallback=fn=>{const id=++nextId;callbacks.set(id,fn);return id};window.__TAURI_INTERNALS__.unregisterCallback=id=>callbacks.delete(id);
window.__TAURI_INTERNALS__.invoke=async(name,args)=>{
 if(name==='plugin:event|listen'){const id=++nextId;listeners.set(id,args);return id}if(name==='plugin:event|unlisten'){listeners.delete(args.eventId);return}
 if(name==='plugin:window|is_maximized')return false;
 if(name==='plugin:window|close'||name==='plugin:window|destroy'){closeCalls++;return}
 assert(name==='dispatch_app_command','unexpected native call '+name);const c=args.command,p=c.payload,ok=payload=>({ok:true,payload}),fail=message=>({ok:false,error:{message}});
 assert(c.source==='ui.frontend'&&c.target==='runtime.elaina','wrong command owner');commands.push(copy(c));
 try{
 if(p.action==='stardust_chat_handoff_ready'){assert(c.kind==='settings_write','handoff readiness must use settings_write');return ok({pending:false});}
 if(['stardust_assistants','stardust_mcp_servers','stardust_backup_status','global_shortcuts'].includes(p.scope))assert(c.kind==='settings_read','global settings additions must remain read-only');
 if(p.scope==='stardust_assistants')return ok({revision:1,selectedId:'default',assistants:[{id:'default',name:'Default',revision:1,settings:{models:copy(saved.stardust.workbench.chat.defaultModels),systemPrompt:'',maxContextMessages:40,sourceLanguage:'auto',targetLanguage:'zh'},display:copy(DEFAULT_STARDUST_CHAT_DISPLAY),outputDirectory:null}]});
 if(p.scope==='stardust_mcp_servers')return ok([]);
 if(p.scope==='stardust_backup_status')return ok({running:false,lastSuccess:null,lastAttempt:null,error:null,retentionWarning:null,nextDue:null});
 if(p.scope==='global_shortcuts')return ok({shortcuts:[]});
 if(p.scope==='runtime_config')return ok(copy(saved));if(p.scope==='dialogue_history')return ok([]);
 if(p.scope==='model_catalog'){const result={version:1,providers:{}};for(const[id,savedConnection]of Object.entries(saved.providers)){const connection=staleCatalog&&id==='Alpha'?{...savedConnection,base_url:'https://fixture.invalid/v1'}:savedConnection;result.providers[id]={host:id==='Alpha'?'fixture.invalid':'unsupported.invalid',endpoint:connection.base_url,source_id:await modelCatalogSourceId(connection),status:'ok',models:[{id:'image',source:'manual',capabilities:[],confidence:'unknown'}]};}return ok(result)}
 if(p.scope==='stardust_drawing_workspaces')return ok(copy(drawingCatalog()));
 if(p.action==='stardust_drawing_workspaces_save'){
  const before=drawingCatalog();assert(p.expected_revision===before.revision&&p.catalog.revision===before.revision,'stale workspace revision');
  const next=copy(p.catalog);assert(next.workspaces.some(w=>w.id==='default')&&next.workspaces.some(w=>w.id===next.selectedId),'missing selected/default workspace');
  const shape=w=>JSON.stringify({name:w.name,defaultModel:w.defaultModel,options:{size:w.options.size??null,quality:w.options.quality??null},outputDirectory:w.outputDirectory});
  next.revision=before.revision+1;for(const w of next.workspaces){const old=before.workspaces.find(v=>v.id===w.id);assert(w.revision===(old?.revision??1),'stale workspace record');w.revision=old?old.revision+(shape(old)===shape(w)?0:1):1;}
  saved.stardust.workbench.drawingWorkspaces=copy(next);if(holdWorkspaceSave){holdWorkspaceSave=false;return await new Promise(resolve=>workspaceSaveRelease=()=>resolve(ok(copy(next))))}return ok(copy(next));
 }
 if(p.action==='stardust_choose_output_directory')return ok(directoryMode==='selected'?{status:'selected',path:'/fixture/chosen-originals'}:{status:directoryMode});
 if(p.action==='stardust_drawing_export_original'){
  const j=jobs.get(p.job_id);assert(j?.status==='completed'&&j.workspaceId===p.workspace_id&&j.revision===p.expected_revision&&p.save_as===true,'export binding invalid');
  assert(!('base64'in p)&&!('preview'in p)&&!('path'in p),'frontend supplied save bytes/path');
  if(saveMode==='error')return fail('native original save failed');
  const filename='original-'+j.id+'.png';let result;
  if(saveMode==='cancelled')result={status:'cancelled',filename};
  else if(saveMode==='unsupported')result={status:'unsupported',data:{filename,mimeType:'image/png',base64:png,sourceId:j.id,sourceRevision:j.revision,outputDirectory:drawingCatalog().workspaces.find(w=>w.id===j.workspaceId)?.outputDirectory??null}};
  else{nativeWrites.push({jobId:j.id,base64:png});result={status:'saved',filename,path:'/fixture/chosen-originals/'+filename};}
  if(holdSave){holdSave=false;return await new Promise(resolve=>saveRelease=()=>resolve(ok(copy(result))))}return ok(result);
 }
 if(p.scope==='stardust_drawing_jobs'){const result=Array.from(jobs.values()).sort((a,b)=>b.updatedAt.localeCompare(a.updatedAt)||a.id.localeCompare(b.id)).map(copy);if(holdList){holdList=false;return await new Promise(resolve=>listRelease=(failRead=false)=>resolve(failRead?fail('old list failure'):ok(result)))}return ok(result)}
 if(p.scope==='stardust_drawing_job'){const j=jobs.get(p.job_id);if(!j)return fail('drawing missing');const result=copy(j);if(wrongRead){wrongRead=false;result.id='wrong.identity'}if(holdRead){holdRead=false;return await new Promise(resolve=>readRelease=(failRead=false)=>resolve(failRead?fail('old job failure'):ok(result)))}return ok(result)}
 if(p.scope==='stardust_drawing_image'){if(imageFail){imageFail=false;return fail('saved image read failed')}const j=copy(jobs.get(p.job_id));assert(j?.status==='completed','image read not completed');const mode=imageTamper;imageTamper='';if(mode==='id')j.id='wrong.image';if(mode==='hash')j.artifact.contentHash='0'.repeat(64);if(mode==='mime')j.artifact.mimeType='image/jpeg';if(mode==='dimensions')j.artifact.width=2;return ok({job:j,originalBase64:png})}
 if(p.action==='stardust_drawing_start'){
  assert(p.route&&p.route.provider&&p.route.model&&!('thinking_mode'in p.route),'missing or mixed drawing route');
  if(saved.providers[p.route.provider].api_type!=='openai_chat')return fail('drawing unsupported Images API');
  const workspace=drawingCatalog().workspaces.find(w=>w.id===p.workspace_id);assert(workspace&&workspace.revision===p.workspace_revision,'invalid/stale drawing workspace');const j=makeJob(p.prompt,p.route,p.options??{},p.workspace_id),accepted=copy(j);if(holdStart){holdStart=false;return await new Promise(resolve=>startRelease=()=>resolve(ok(accepted)))}return ok(accepted);
 }
 if(p.action==='stardust_drawing_cancel'){const j=jobs.get(p.job_id);assert(j,'cancel missing');if(['queued','running'].includes(j.status))transition(j,'cancelled');return ok(copy(j))}
 if(p.action==='stardust_drawing_delete'){if(deleteFail){deleteFail=false;return ok({success:true,deleted:false})}return ok({success:true,deleted:jobs.delete(p.job_id)})}
 if(p.action==='save_stardust_config'){assert(JSON.stringify(p.expected_stardust)===JSON.stringify(saved.stardust),'defaults snapshot missing or stale');saved.stardust=copy(p.stardust);return ok({success:true,stardust:copy(saved.stardust)})}
 throw Error('unexpected protocol '+JSON.stringify(p));
 }catch(error){return fail(String(error))}
};
const emit=async(event,payload)=>{for(const[id,args]of Array.from(listeners))if(args.event===event)await callbacks.get(args.handler)?.({event,id,payload})};
function Fixture(){const[key,setKey]=useState(0);window.remountWorkbench=()=>setKey(k=>k+1);return <App key={key}/>}
createRoot(document.getElementById('root')).render(<Fixture/>);
const nav=id=>{const node=document.querySelector('[data-stardust-navigation="'+id+'"]');return node},close=()=>document.querySelector('[data-conversation-navigation="close"]'),field=label=>document.querySelector('[aria-label="'+label+'"]');
const AREA_OF={chat:'workshop',translation:'workshop',drawing:'workshop',code:'workshop',files:'workshop',knowledge:'workshop',notes:'workshop',settings:'workshop',conversation:'turbulence',activities:'turbulence'};
// Navigate like a user: the rail inside 魔女工坊, back buttons elsewhere, area cards from home.
const go=async id=>{
 await pause();
 if(!nav(id)&&id==='home'){for(let i=0;i<3&&!document.querySelector('[data-stardust-area-card]');i++){const back=document.querySelector('[data-conversation-navigation="back"]');if(!back)break;back.click();await pause()}return}
 if(!nav(id)&&AREA_OF[id]){if(!document.querySelector('[data-stardust-area-card]'))await go('home');document.querySelector('[data-stardust-area-card="'+AREA_OF[id]+'"]')?.click();await wait(()=>nav(id))}
 nav(id).click()
};
const root=()=>document.querySelector('[data-stardust-drawing]'),btn=text=>Array.from(root()?.querySelectorAll('button')??[]).find(b=>b.textContent.trim()===text),jobButton=id=>document.querySelector('[data-drawing-job="'+id+'"]');
const selected=()=>document.querySelector('[data-drawing-selected]'),status=()=>selected()?.querySelector('h3')?.textContent;
const input=async(label,value)=>{const e=field(label);assert(e,'missing '+label);const type=e.tagName==='TEXTAREA'?HTMLTextAreaElement:HTMLInputElement;Object.getOwnPropertyDescriptor(type.prototype,'value').set.call(e,value);e.dispatchEvent(new Event('input',{bubbles:true}));await pause()};
const choose=(e,value)=>pick(e,value);
const actions=name=>commands.filter(c=>c.payload.action===name),reads=scope=>commands.filter(c=>c.payload.scope===scope);
const checks=[],browserErrors=[];window.addEventListener('error',e=>browserErrors.push(String(e.error??e.message)));window.addEventListener('unhandledrejection',e=>browserErrors.push(String(e.reason)));
(async()=>{
 await wait(()=>document.querySelector('[data-stardust-area-card="workshop"]'));assert(document.querySelector('[data-stardust-workspace="home"]')?.textContent.includes('魔女工坊')&&document.querySelector('[data-stardust-workspace="home"]')?.textContent.includes('时空乱流'),'central product areas missing');await go('drawing');await wait(()=>jobButton(previous.id));await waitOptions('stardust-drawing-model',list=>list.some(o=>o.value===JSON.stringify(['Alpha','image'])));
 const model=()=>selectTrigger('stardust-drawing-model');assert(model().dataset.value==='','Lumos/chapter supplied a hidden drawing default');assert(!(await optionsOf(model())).some(o=>o.text.includes('文本生成')),'drawing model has chat capability warning');
 assert(status()==='生成已中断'&&actions('stardust_drawing_start').length===0,'recovery replayed old generation');btn('生成图片').click();await wait(()=>root().textContent.includes('请填写绘图描述'));await input('绘图描述','  exact\\n画面  ');btn('生成图片').click();await wait(()=>root().textContent.includes('请明确选择绘图模型'));assert(actions('stardust_drawing_start').length===0&&field('绘图描述').value==='  exact\\n画面  ','empty route reached backend or cleared literal prompt');
 await choose(model(),JSON.stringify(['Beta','image']));btn('生成图片').click();await wait(()=>root().textContent.includes('unsupported Images API'));assert(jobs.size===1&&field('绘图描述').value==='  exact\\n画面  ','unsupported API admitted job or lost draft');
 await choose(model(),JSON.stringify(['Alpha','image']));await input('绘图描述','🌙'.repeat(12001));btn('生成图片').click();await wait(()=>root().textContent.includes('最多 12000'));assert(actions('stardust_drawing_start').length===1,'overlimit Unicode prompt sent');await input('绘图描述','  exact\\n画面  ');
 holdStart=true;btn('生成图片').click();close().click();await wait(()=>startRelease);assert(close().disabled,'start acknowledgement does not lock close');const escape=new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true});window.dispatchEvent(escape);assert(escape.defaultPrevented,'pending start Escape escaped');await emit('tauri://close-requested',null);assert(closeCalls===0,'pending start native close escaped');
 const actual=Array.from(jobs.values()).at(-1),wire=actions('stardust_drawing_start').at(-1).payload;assert(wire.prompt==='  exact\\n画面  '&&Object.keys(wire.options).length===0,'literal prompt/auto options changed');await go('home');await wait(()=>document.querySelector('[data-stardust-workspace="home"]'));await go('drawing');await pause();assert(field('绘图描述').value==='  exact\\n画面  ','pending draft lost on navigation');
 await finish(actual);btn('刷新记录').click();await wait(()=>jobButton(actual.id)?.textContent.includes('已完成'));imageFail=true;startRelease();startRelease=null;await wait(()=>!close().disabled&&root().textContent.includes('saved image read failed'));assert(status()==='已完成'&&field('绘图描述').value==='','late queued ACK overwrote completed row or failed to clear accepted draft');const startsBeforeRead=actions('stardust_drawing_start').length;
 btn('重新读取图片').click();await wait(()=>root().querySelector('[data-drawing-image]')?.naturalWidth===1,'saved PNG did not decode');assert(actions('stardust_drawing_start').length===startsBeforeRead&&root().querySelector('[data-drawing-image]').src.startsWith('data:image/png;base64,'),'readback retry regenerated or used remote/path image');
 const frame=document.querySelector('[data-stardust-frame]').getBoundingClientRect(),workspace=root().getBoundingClientRect();assert(workspace.bottom<=frame.bottom&&workspace.right<=frame.right,'drawing escaped shared frame');assert(root().querySelector('figcaption').textContent.includes('1 × 1')&&root().querySelector('figcaption').textContent.includes('image/png')&&!root().querySelector('figcaption').textContent.includes(actual.artifact.contentHash),'saved image caption is incomplete or exposes internal hash');assert(root().textContent.includes('应用保持运行')&&root().textContent.includes('重启应用会中断'),'background generation lifecycle unclear');
 saveMode='cancelled';btn('保存图片').click();await wait(()=>root().textContent.includes('已取消保存'));assert(nativeWrites.length===0&&downloads.length===0,'cancelled picker wrote/downloaded bytes');
 saveMode='error';btn('保存图片').click();await wait(()=>root().textContent.includes('native original save failed'));assert(downloads.length===0&&root().querySelector('[data-drawing-image]'),'native save failure downloaded or lost image');
 saveMode='saved';holdSave=true;btn('保存图片').click();await wait(()=>saveRelease);assert(close().disabled,'pending native save failed close guard');await go('home');await wait(()=>document.querySelector('[data-stardust-workspace="home"]'));await go('drawing');await pause();saveRelease();saveRelease=null;await wait(()=>root().textContent.includes('图片已保存')&&!close().disabled);assert(nativeWrites.at(-1).jobId===actual.id&&nativeWrites.at(-1).base64===png,'native save did not use authoritative original bytes');
 saveMode='unsupported';btn('保存图片').click();await wait(()=>downloads.length===1&&downloadBytes.length===1&&root().textContent.includes('已发起浏览器下载'));assert(JSON.stringify(downloadBytes[0])===JSON.stringify(Array.from(bytes))&&downloads[0].name==='original-'+actual.id+'.png'&&downloads[0].href.startsWith('blob:'),'browser fallback reencoded preview or lost original bytes');assert(!root().textContent.includes('图片已保存：'),'browser initiated download claimed verified disk save');saveMode='saved';
 checks.push('completed original image save control with job/workspace/revision binding','native picker cancellation performs no write/download','native save errors preserve image and never trigger browser fallback','pending image save guards close and survives area navigation','actual browser Blob download preserves exact original bytes and truthful wording');
 checks.push('real drawing navigation and explicit independent model selection','interrupted recovery without provider replay','literal prompt/Unicode bound and omitted automatic options','unsupported API rejection preserves draft and catalog','synchronous pending start close/native/Escape fence with navigation retention','late queued ACK cannot replace completed poll result','real PNG preview hash/dimensions and readback retry without regeneration','drawing/gallery stay within the single platform frame');

 for(const mode of ['id','hash','mime','dimensions']){await go('home');await pause();await go('drawing');await pause();jobButton(previous.id).click();await pause();imageTamper=mode;jobButton(actual.id).click();await wait(()=>root().textContent.includes('图片读取失败'));assert(!root().querySelector('[data-drawing-image]'),'tampered '+mode+' image exposed');btn('重新读取图片').click();await wait(()=>root().querySelector('[data-drawing-image]')?.naturalWidth===1)}
 assert(actions('stardust_drawing_start').length===startsBeforeRead,'tampered image retry generated again');
 const racing=makeJob('running race');transition(racing,'running');btn('刷新记录').click();await wait(()=>jobButton(racing.id));holdRead=true;jobButton(racing.id).click();await wait(()=>readRelease);await finish(racing);btn('读取任务状态').click();await wait(()=>status()==='已完成');readRelease(true);readRelease=null;await pause();assert(!root().textContent.includes('old job failure')&&status()==='已完成','superseded job failure/stale phase affected current selection');
 holdList=true;btn('刷新记录').click();await wait(()=>listRelease);btn('刷新记录').click();await pause();listRelease(true);listRelease=null;await pause();assert(!root().textContent.includes('old list failure'),'superseded list failure surfaced');
 wrongRead=true;btn('读取任务状态').click();await wait(()=>root().textContent.includes('其他绘图任务'));assert(selected().dataset.drawingSelected===racing.id,'other identity changed selected job');
 const active=makeJob('cancel this');transition(active,'running');btn('刷新记录').click();await wait(()=>jobButton(active.id));jobButton(active.id).click();await wait(()=>status()==='正在生成');btn('停止生成').click();await wait(()=>status()==='已取消'&&!close().disabled);assert(actions('stardust_drawing_cancel').at(-1).payload.job_id===active.id,'cancel targeted other job');
 const immutable=copy(active);transition(active,'running');btn('刷新记录').click();await pause();assert(status()==='已取消','late running result revived cancelled job');jobs.set(active.id,immutable);
 btn('使用此描述再绘制').click();await pause();assert(field('绘图描述').value==='cancel this'&&actions('stardust_drawing_start').length===startsBeforeRead,'retry autostarted');await choose(field('图片尺寸'),'1024x1536');await choose(field('图片质量'),'high');btn('生成图片').click();await wait(()=>jobs.size===5&&!close().disabled);const retried=Array.from(jobs.values()).at(-1);assert(retried.id!==active.id&&retried.options.size==='1024x1536'&&retried.options.quality==='high','retry did not create explicit new job/options');transition(retried,'failed','provider option rejected');btn('刷新记录').click();await wait(()=>status()==='生成失败');assert(root().textContent.includes('provider option rejected'),'provider error hidden');
 deleteFail=true;btn('删除绘图').click();await wait(()=>btn('确认删除绘图'));btn('确认删除绘图').click();await wait(()=>root().textContent.includes('服务未确认删除'));assert(jobs.has(retried.id)&&jobButton(retried.id),'false delete removed row');btn('确认删除绘图').click();await wait(()=>!jobButton(retried.id));assert(!jobs.has(retried.id),'delete did not remove durable job');
 checks.push('wrong ID/hash/MIME/decoded dimensions reject preview without regeneration','superseded read/list failures and identity fences','cancel is owned and terminal state resists stale polling','explicit retry creates a new task with selected size/quality','durable provider error and acknowledged delete retry');

 const generations=actions('stardust_drawing_start').length;window.remountWorkbench();await go('drawing');await wait(()=>jobButton(actual.id));assert(!jobButton(retried.id)&&actions('stardust_drawing_start').length===generations,'remount recreated deleted task or replayed generation');jobButton(actual.id).click();await wait(()=>root().querySelector('[data-drawing-image]')?.naturalWidth===1);assert(!close().disabled,'durable job unnecessarily blocks close');
 await go('settings');await waitOptions('stardust-default-drawing-model',list=>list.some(o=>o.value===JSON.stringify(['Alpha','image'])));const defaults=()=>selectTrigger('stardust-default-drawing-model');assert(defaults().dataset.value==='','default read inherited another owner');await choose(defaults(),JSON.stringify(['Alpha','image']));const save=Array.from(document.querySelectorAll('[data-stardust-global-settings] button')).find(b=>b.textContent.trim()==='保存全部默认设置');assert(save,'defaults save missing');save.click();await wait(()=>saved.stardust.workbench.drawing.defaultModel?.model==='image'&&!close().disabled);
 assert(saved.stardust.workbench.drawing.future==='keep-drawing'&&saved.stardust.workbench.future==='keep'&&saved.stardust.future==='preserve','additive setting properties lost');assert(JSON.stringify({providers:saved.providers,companion:saved.companion,image_primary:saved.image_primary,reason_primary:saved.reason_primary,chapter:saved.stardust.modelPrimary,presets:saved.stardust.promptPresets,chat:saved.stardust.workbench.chat,translation:saved.stardust.workbench.translation})===untouched,'drawing setting changed other owner/defaults');
 window.remountWorkbench();await go('drawing');await wait(()=>selectTrigger('stardust-drawing-model')?.dataset.value===JSON.stringify(['Alpha','image']));assert(actions('stardust_drawing_start').length===generations,'default route generated automatically');
 const otherActive=makeJob('other workspace still running');transition(otherActive,'running');const otherSnapshot=JSON.stringify(otherActive);
 btn('新建工作区').click();await wait(()=>field('绘图工作区名称'));await input('绘图工作区名称','图像草稿室');await choose('stardust-drawing-workspace-model',JSON.stringify(['Alpha','image']));await choose(field('工作区图片尺寸'),'1024x1536');await choose(field('工作区图片质量'),'high');btn('选择目录').click();await wait(()=>field('绘图输出目录').value==='/fixture/chosen-originals');
 holdWorkspaceSave=true;btn('创建工作区').click();await wait(()=>workspaceSaveRelease);assert(close().disabled,'pending workspace CAS failed close guard');const createdCatalog=copy(drawingCatalog()),workspaceId=createdCatalog.selectedId;assert(workspaceId!=='default','workspace identity reused default');workspaceSaveRelease();workspaceSaveRelease=null;await wait(()=>field('绘图工作区').dataset.value===workspaceId&&!close().disabled);assert(!jobButton(actual.id)&&!jobButton(otherActive.id)&&JSON.stringify(otherActive)===otherSnapshot,'workspace selection leaked gallery or changed active job');assert(model().dataset.value===JSON.stringify(['Alpha','image'])&&field('图片尺寸').dataset.value==='1024x1536'&&field('图片质量').dataset.value==='high','saved workspace defaults not applied');
 await input('绘图描述','named workspace image');btn('生成图片').click();await wait(()=>Array.from(jobs.values()).some(j=>j.prompt==='named workspace image')&&!close().disabled);const named=Array.from(jobs.values()).find(j=>j.prompt==='named workspace image'),namedSnapshot=JSON.stringify(named);assert(named.workspaceId===workspaceId&&named.options.size==='1024x1536'&&named.options.quality==='high','new job lost owned defaults/membership');
 await input('绘图工作区名称','未保存的名称');saved.stardust.workbench.drawingWorkspaces.revision++;const concurrentCatalog=JSON.stringify(drawingCatalog());btn('保存工作区设置').click();await wait(()=>root().textContent.includes('stale workspace revision'));assert(field('绘图工作区名称').value==='未保存的名称'&&JSON.stringify(drawingCatalog())===concurrentCatalog&&JSON.stringify(named)===namedSnapshot,'stale preferences write lost draft/catalog/active job');btn('重新读取工作区').click();await wait(()=>field('绘图工作区名称').value==='图像草稿室');await input('绘图工作区名称','持久绘图室');await choose(field('工作区图片质量'),'low');btn('保存工作区设置').click();await wait(()=>drawingCatalog().workspaces.find(w=>w.id===workspaceId)?.name==='持久绘图室'&&!close().disabled);assert(JSON.stringify(named)===namedSnapshot,'workspace edits rewrote active job snapshot');
 directoryMode='cancelled';btn('选择目录').click();await wait(()=>root().textContent.includes('已取消选择输出目录'));assert(field('绘图输出目录').value==='/fixture/chosen-originals','directory cancellation erased stored choice');directoryMode='selected';
 await choose(field('绘图工作区'),'default');await wait(()=>jobButton(actual.id)&&jobButton(otherActive.id)&&!jobButton(named.id));const afterWorkspaceStarts=actions('stardust_drawing_start').length;window.remountWorkbench();await go('drawing');await wait(()=>field('绘图工作区')?.dataset.value==='default'&&jobButton(actual.id));assert(actions('stardust_drawing_start').length===afterWorkspaceStarts,'workspace remount replayed generation');await choose(field('绘图工作区'),workspaceId);await wait(()=>jobButton(named.id)&&!jobButton(actual.id));await finish(named);btn('刷新记录').click();await wait(()=>status()==='已完成'&&root().querySelector('[data-drawing-image]'));btn('工作区设置').click();await wait(()=>field('绘图工作区名称'));assert(field('绘图工作区名称').value==='持久绘图室'&&field('工作区图片质量').dataset.value==='low'&&field('绘图输出目录').value==='/fixture/chosen-originals','named preferences failed remount');
 btn('移除工作区配置').click();await wait(()=>btn('确认移除工作区'));btn('确认移除工作区').click();await wait(()=>field('绘图工作区').dataset.value==='default'&&jobButton(named.id));assert(jobs.has(named.id)&&named.workspaceId===workspaceId&&!drawingCatalog().workspaces.some(w=>w.id===workspaceId),'workspace removal deleted image or changed immutable ownership');assert(JSON.stringify(otherActive)===otherSnapshot,'workspace settings mutated another active job');
 checks.push('named workspace model/size/quality/output directory persists through CAS','pending workspace save guards close without stopping other jobs','workspace catalog/gallery and new-job membership remain independent','stale workspace CAS preserves draft and active job snapshots','directory picker cancellation preserves output preference','persisted selection/preferences reread across App remount without generation','removing workspace retains immutable image/history under default');
 saved.providers.Alpha.base_url='https://rotated.invalid/v1';staleCatalog=true;const catalogsBefore=reads('model_catalog').length;btn('读取绘图模型').click();await wait(()=>reads('model_catalog').length>catalogsBefore);await waitOptions('stardust-drawing-model',list=>!list.some(o=>!o.disabled&&o.value===JSON.stringify(['Alpha','image'])));assert(model().dataset.value===JSON.stringify(['Alpha','image']),'stale catalog reset explicit current choice');staleCatalog=false;btn('读取绘图模型').click();await waitOptions('stardust-drawing-model',list=>list.some(o=>!o.disabled&&o.value===JSON.stringify(['Alpha','image'])));assert(!(await optionsOf(model())).some(o=>o.text.includes('文本生成')),'rotated drawing catalog picked chat warnings');
 checks.push('remount recovers saved gallery and previews without replay','global drawing default CAS preserves chapter/Lumos/chat/additive settings','independent persisted drawing default with no automatic start','endpoint-source catalog fence without capability guessing');
 const evidence=document.createElement('pre');evidence.id='evidence';evidence.textContent=JSON.stringify({passed:true,checks,jobs:jobs.size,starts:generations,imageReads:reads('stardust_drawing_image').length,cancels:actions('stardust_drawing_cancel').length});document.body.append(evidence);
})().catch(error=>{const evidence=document.createElement('pre');evidence.id='evidence';evidence.textContent=JSON.stringify({passed:false,error:String(error),checks,workspace:document.querySelector('[data-stardust-workspace]')?.dataset.stardustWorkspace,status:root()?.querySelector('[role="status"]')?.textContent,selected:status(),jobs:jobs.size,browserErrors,body:document.body.textContent.slice(-1500),lastCommands:commands.slice(-6).map(c=>c.payload.scope??c.payload.action)});document.body.append(evidence)});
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
    const child = spawn(browser, ["--headless=new", "--disable-gpu", "--no-first-run", "--disable-background-networking", "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1", "--user-data-dir=" + profile,
      "--virtual-time-budget=24000", "--window-size=1280,1000", "--dump-dom", `http://127.0.0.1:${server.address().port}/`], { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] });
    child.stdout.on("data", (bytes) => output += bytes); child.stderr.on("data", (bytes) => errors += bytes);
    child.on("error", fail);
    const timer = setTimeout(() => { child.kill(); fail(new Error("Rendered drawing browser timeout")); }, 45000);
    child.on("close", (code) => { clearTimeout(timer); code === 0 ? done() : fail(new Error(`Browser exit ${code}`)); });
  });
  const match = output.match(/<pre id="evidence">([^<]+)<\/pre>/);
  if (!match) throw new Error("No rendered drawing evidence: " + errors.slice(-1200));
  const result = JSON.parse(match[1].replaceAll("&amp;", "&").replaceAll("&quot;", '"').replaceAll("&gt;", ">").replaceAll("&lt;", "<"));
  console.log(JSON.stringify({ ...result, productionCss: cssName, productionStyles: cssNames }, null, 2));
  if (!result.passed) throw new Error(result.error);
} finally {
  if (server) await new Promise((done) => server.close(done));
  for (const dir of [fixture, profile]) try { rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 }); } catch {}
}
