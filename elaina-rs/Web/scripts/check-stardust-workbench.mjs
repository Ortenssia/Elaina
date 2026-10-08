import { readFileSync, readdirSync, writeFileSync, mkdtempSync, existsSync, rmSync } from "node:fs";
import { resolve, join, sep, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { build } from "vite";

// Real App router, Stardust shell, settings controller, chapter controller and
// command bus. Only native transport/provider persistence are deterministic.
// Run after the production Web build so computed styles use the current CSS.
const web = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "elaina-stardust-workbench-"));
const profile = mkdtempSync(join(tmpdir(), "elaina-stardust-browser-"));
const source = (file) => JSON.stringify(join(web, "src", file).replaceAll("\\", "/"));
const browser = process.env.ELAINA_TEST_BROWSER || (process.platform === "win32"
  ? join(process.env["ProgramFiles(x86)"], "Microsoft/Edge/Application/msedge.exe") : "chromium");
const assets = join(web, "dist/assets");
const cssName = readFileSync(join(web, "dist/index.html"), "utf8").match(/<link[^>]+href="\/assets\/([^"/]+\.css)"/)?.[1];
if (!cssName) throw new Error("Build the production Web CSS before running the rendered workbench test");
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
import{DEFAULT_STARDUST_CHAT_DISPLAY}from ${source("Service/stardustWorkspaceTypes.ts")};
const copy=v=>structuredClone(v);const assert=(v,m)=>{if(!v)throw Error(m)};
const pause=()=>new Promise(r=>setTimeout(r,20));
const wait=async(fn,message='condition timeout')=>{await pause();for(let i=0;i<180;i++){if(fn())return;await pause()}throw Error(message+' '+String(fn))};
const selectTrigger=target=>typeof target==='string'?Array.from(document.querySelectorAll('[data-name="'+target+'"],[role="combobox"][aria-label="'+target+'"]')).find(e=>!e.closest('[hidden]'))??null:target;
const optionsOf=async target=>{const t=selectTrigger(target);if(!t||t.disabled)return[];if(t.dataset.state!=='open'){t.click();await pause()}const list=Array.from(document.querySelectorAll('[role="option"]')).map(o=>({value:o.dataset.value,disabled:o.hasAttribute('data-disabled'),text:o.textContent,textContent:o.textContent}));(document.activeElement??document.body).dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await pause();return list};
const waitOptions=async(target,test,message='option condition timeout')=>{for(let i=0;i<90;i++){if(test(await optionsOf(target)))return;await pause()}throw Error(message+' '+String(test))};
const pick=async(target,value)=>{const t=selectTrigger(target);if(!t)throw Error('missing select '+target);if(t.dataset.state!=='open')t.click();let option;for(let i=0;i<90&&!option;i++){await pause();option=Array.from(document.querySelectorAll('[role="option"]')).find(o=>o.dataset.value===value)}if(!option)throw Error('missing option '+value+' in '+target);option.click();await pause()};
const canonical=value=>JSON.stringify((function sort(v){return Array.isArray(v)?v.map(sort):v&&typeof v==='object'?Object.fromEntries(Object.keys(v).sort().map(k=>[k,sort(v[k])])):v})(value));
const originalProvider={api_type:'openai_chat',base_url:'https://a.invalid/v1',api_key:'fixture-key',timeout_seconds:60,max_tokens:3000,temperature:0.5,model_parameters:{retained:{max_tokens:1234}}};
let saved={providers:{Alpha:copy(originalProvider),Other:{...originalProvider,base_url:'https://other.invalid/v1'}},
 companion:{session_id:'lumos.fixture',voice_thoughts:true},reason_primary:{provider:'Other',model:'lumos-model'},
 stardust:{modelPrimary:{provider:'Alpha',model:'model-a'},modelBackup:null,persona:'original chapter',voiceEnabled:false,
 director:{pace:'natural',initiative:'natural',narration:'light',perspective:'third_person',allowUserActions:false},
 maxBeats:4,speechLookahead:2,worldBookMaxEntries:6,worldBookMaxChars:1800,styleExampleMax:2,cardImportEnabled:true,
 promptPresets:{enabled:true,selectedPresetId:'retained',preferCharacterPrompts:true,presets:[{id:'retained',name:'Retained',mainPrompt:'keep exact',postHistoryInstructions:'keep post'}]},
 futureWorkspace:{retained:'unknown additive setting'}},traveler:{name:'unchanged'}};
const ownedUnchanged=copy({companion:saved.companion,reason_primary:saved.reason_primary,traveler:saved.traveler,Other:saved.providers.Other});
const prompts=copy(saved.stardust.promptPresets);let writes=[],closeCalls=0,destroyCalls=0,lastTurn,historyReads=0,minimizeCalls=0,maximizeCalls=0,maximized=false,failMinimize=false,failClose=false,ignoreMaximize=false,holdMaximumRead=false,maximumReadRelease;
let failProvider=false,providerRelease,initialCatalogRelease,refreshRelease,holdRefresh=false;
const mcpServers=[],mcpReads=new Map(),mcpWrites=[];
const callbacks=new Map(),listeners=new Map();let nextId=0;
const entry=async(config,models)=>({host:new URL(config.base_url).host,endpoint:config.base_url.replace(/\\/+$/,''),source_id:await modelCatalogSourceId(config),status:'ok',models:models.map(id=>({id,source:'live',capabilities:['capability.text_generation'],confidence:'declared'}))});
const session=()=>({id:'stardust.default',activeCharacterId:'elaina',activeBranchId:'branch',branches:[{id:'branch',selectedAlternativeIds:[]}],alternatives:[],scene:{},importedCards:[]});
window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:(_event,id)=>listeners.delete(id)};
window.__TAURI_INTERNALS__.transformCallback=fn=>{const id=++nextId;callbacks.set(id,fn);return id};
window.__TAURI_INTERNALS__.unregisterCallback=id=>callbacks.delete(id);
window.__TAURI_INTERNALS__.invoke=async(name,args)=>{
 if(name==='plugin:event|listen'){const id=++nextId;listeners.set(id,args);return id}
 if(name==='plugin:event|unlisten'){listeners.delete(args.eventId);return}
 if(name==='plugin:window|is_maximized'){const result=maximized;if(holdMaximumRead){holdMaximumRead=false;return await new Promise(resolve=>maximumReadRelease=()=>resolve(result))}return result}
 if(name==='plugin:window|minimize'){if(failMinimize){failMinimize=false;throw Error('fixture minimize failure')}minimizeCalls++;return}
 if(name==='plugin:window|toggle_maximize'){maximizeCalls++;if(ignoreMaximize){ignoreMaximize=false;return}maximized=!maximized;return}
 if(name==='plugin:window|close'){if(failClose){failClose=false;throw Error('fixture close failure')}closeCalls++;return}
 if(name==='plugin:window|destroy'){destroyCalls++;return}
 assert(name==='dispatch_app_command','unexpected native call '+name);
 const c=args.command,p=c.payload;assert(c.source==='ui.frontend','wrong source');
 const ok=payload=>({ok:true,payload});const fail=message=>({ok:false,error:{message}});
 if(p.action==='stardust_chat_handoff_ready'){
  assert(c.kind==='settings_write'&&c.target==='runtime.elaina','handoff readiness ownership');
  return ok({pending:false});
 }
 if(p.scope==='runtime_config')return ok(copy(saved));
 if(p.scope==='stardust_assistants'){
  assert(c.kind==='settings_read'&&c.target==='runtime.elaina','assistant picker must only read the catalog');
  return ok({revision:1,selectedId:'default',assistants:[{id:'default',name:'Default',revision:1,settings:{models:[],systemPrompt:'',maxContextMessages:40},display:DEFAULT_STARDUST_CHAT_DISPLAY,outputDirectory:null}]});
 }
 if(p.scope==='stardust_backup_status')return ok({running:false,lastSuccess:null,lastAttempt:null,error:null,retentionWarning:null,nextDue:null});
 if(p.scope==='global_shortcuts')return ok({shortcuts:[{id:'companion',requested:'Ctrl+Space',active:'Ctrl+Space',state:'supported',registration:'registered',message:''}]});
 if(p.scope==='model_catalog'){
  const snapshot={version:1,providers:{Alpha:await entry(copy(originalProvider),['model-a'])}};
  return await new Promise(resolve=>initialCatalogRelease=()=>resolve(ok(snapshot)));
 }
 if(p.scope==='conversation_session')return ok(session());
 if(p.scope==='dialogue_history'){historyReads++;return fail('Lumos history must not be read by Stardust')}
 if(p.action==='upsert_provider_config'){
  assert(c.target==='runtime.elaina'&&c.kind==='settings_write','provider ownership');
  assert(Object.prototype.hasOwnProperty.call(p,'expected_provider'),'missing expected provider');
  writes.push(copy(p));if(providerRelease===true)await new Promise(resolve=>providerRelease=resolve);
  if(failProvider){failProvider=false;return fail('fixture provider failure')}
  const current=Object.prototype.hasOwnProperty.call(saved.providers,p.provider_id)?saved.providers[p.provider_id]:null;
  if(canonical(p.expected_provider)!==canonical(current))return fail('fixture provider conflict');
  saved.providers[p.provider_id]=copy(p.provider);return ok({success:true,providers:copy(saved.providers)});
 }
 if(p.action==='save_stardust_config'){
  assert(c.target==='runtime.elaina'&&c.kind==='settings_write','defaults ownership');
  writes.push(copy(p));if(canonical(p.expected_stardust)!==canonical(saved.stardust))return fail('fixture Stardust conflict');
  saved.stardust=copy(p.stardust);return ok({success:true,stardust:copy(saved.stardust)});
 }
 if(p.action==='refresh_provider_models'||p.action==='upsert_manual_model'){
  const models=p.action==='upsert_manual_model'?[p.model]:[new URL(p.provider_config.base_url).host.startsWith('c.')?'model-c':'model-b'];
  const result=await entry(copy(p.provider_config),models);
  if(holdRefresh){holdRefresh=false;return await new Promise(resolve=>refreshRelease=()=>resolve(ok(result)))}
  return ok(result);
 }
 if(c.kind==='dialogue_send_text'){
  assert(c.target==='engine.stardust.conversation'&&p.owner==='stardust'&&p.subsystem==='conversation','chapter owner route');
  lastTurn=c.correlation_id;return ok({accepted:true});
 }
 if(p.scope==='stardust_mcp_servers'){
  // A connecting server settles on the second read, so the view must poll.
  for(const server of mcpServers)if(server.status.health==='connecting'){const reads=(mcpReads.get(server.id)??0)+1;mcpReads.set(server.id,reads);
   if(reads>=2)server.status={health:'degraded',tools:['capability.mcp.'+server.id+'.echo'],skipped:[{name:'linked',reason:'参数结构无法校验：$defs'}],error:null}}
  return ok(copy(mcpServers));
 }
 if(typeof p.action==='string'&&p.action.startsWith('stardust_mcp_server_')){
  assert(c.kind==='settings_write'&&c.target==='runtime.elaina','MCP ownership');mcpWrites.push(copy(p));
  const now='2026-10-06T00:00:00Z',status=enabled=>({health:enabled?'connecting':'disabled',tools:[],skipped:[],error:null}),server=mcpServers.find(s=>s.id===p.id);
  if(p.action==='stardust_mcp_server_create'){if(server)return fail('used id');const created={id:p.id,revision:1,...copy(p.server),createdAt:now,updatedAt:now,status:status(p.server.enabled)};mcpServers.push(created);mcpReads.set(p.id,0);return ok(copy(created))}
  if(!server)return fail('missing MCP server');
  if(p.action==='stardust_mcp_server_save'){if(p.expected_revision!==server.revision)return fail('stale MCP server');Object.assign(server,copy(p.server),{revision:server.revision+1,status:status(p.server.enabled)});mcpReads.set(p.id,0);return ok(copy(server))}
  if(p.action==='stardust_mcp_server_refresh'){server.status=status(true);mcpReads.set(p.id,0);return ok(copy(server))}
  if(p.action==='stardust_mcp_server_delete'){if(p.expected_revision!==server.revision)return fail('stale MCP server');mcpServers.splice(mcpServers.indexOf(server),1);return ok({success:true})}
 }
 throw Error('unexpected protocol '+c.kind+' '+JSON.stringify(p));
};
const emit=async(event,payload)=>{for(const[id,args]of Array.from(listeners))if(args.event===event)await callbacks.get(args.handler)?.({event,id,payload})};
function Fixture(){const[key,setKey]=useState(0);window.remountWorkbench=()=>setKey(k=>k+1);return <App key={key}/>}
createRoot(document.getElementById('root')).render(<Fixture/>);
const nav=id=>{const element=document.querySelector('[data-stardust-navigation="'+id+'"]');return element};
const AREA_OF={chat:'workshop',translation:'workshop',drawing:'workshop',hub:'workshop',files:'workshop',knowledge:'workshop',notes:'workshop',settings:'workshop',conversation:'turbulence',activities:'turbulence'};
// Navigate like a user: the rail inside 魔女工坊, back buttons elsewhere, area cards from home.
const go=async id=>{
 await pause();
 if(!nav(id)&&id==='home'){for(let i=0;i<3&&!document.querySelector('[data-stardust-area-card]');i++){const back=document.querySelector('[data-conversation-navigation="back"]');if(!back)break;back.click();await pause()}return}
 if(!nav(id)&&AREA_OF[id]){if(!document.querySelector('[data-stardust-area-card]'))await go('home');document.querySelector('[data-stardust-area-card="'+AREA_OF[id]+'"]')?.click();await wait(()=>nav(id))}
 nav(id).click()
};
const close=()=>document.querySelector('[data-conversation-navigation="close"]');
const field=label=>document.querySelector('[aria-label="'+label+'"]');
const btn=text=>Array.from(document.querySelectorAll('button')).find(b=>b.textContent.trim()===text);
const input=async(label,value)=>{const e=field(label);assert(e,'missing '+label);const type=e.tagName==='TEXTAREA'?HTMLTextAreaElement:HTMLInputElement;Object.getOwnPropertyDescriptor(type.prototype,'value').set.call(e,value);e.dispatchEvent(new Event('input',{bubbles:true}));await pause()};
const choose=pick;
const modelSpan=id=>Array.from(document.querySelectorAll('[aria-label="当前接口模型"] span')).some(e=>e.textContent===id);
(async()=>{
 await wait(()=>document.querySelector('[data-stardust-area-card="workshop"]'),'real App platform routing');
 const frame=document.querySelector('[data-stardust-frame]');assert(document.querySelectorAll('[data-stardust-frame]').length===1,'multiple frames');
 const style=getComputedStyle(frame),rect=frame.getBoundingClientRect();
 const frameMetrics={width:rect.width,height:rect.height,border:style.borderTopWidth,radius:style.borderRadius,shadow:style.boxShadow,clipping:style.overflowX};
 assert(style.borderTopWidth==='1px'&&style.borderRadius==='16px'&&style.boxShadow==='none','frame style');
 assert(style.overflowX==='hidden'&&style.overflowY==='hidden','frame does not clip');
 const ancestors=[document.documentElement,document.body,document.getElementById('root'),frame.parentElement];
 for(const e of ancestors){const s=getComputedStyle(e);assert(s.borderTopWidth==='0px'&&s.borderRadius==='0px'&&s.boxShadow==='none','extra host frame');}
 assert(Math.abs(rect.width-window.innerWidth)<1&&Math.abs(rect.height-window.innerHeight)<1,'frame does not fit host');
 const workspaceRect=document.querySelector('[data-stardust-workspace]').getBoundingClientRect();
 assert(!document.querySelector('nav[aria-label="Stardust 工作区"]')&&Math.abs(workspaceRect.width-rect.width)<3,'permanent product sidebar remains');
 assert(document.querySelectorAll('[data-stardust-area-card]').length===2&&Array.from(document.querySelectorAll('[data-stardust-area-card] h4')).map(e=>e.textContent).join('|')==='魔女工坊|时空乱流','requested centered areas missing');
 assert(!nav('history')&&!document.querySelector('[data-stardust-navigation="memories"]')&&historyReads===0,'Lumos daily-history route/read remains');
 const areaCards=Array.from(document.querySelectorAll('[data-stardust-area-card]')).map(e=>e.getBoundingClientRect());assert(Math.abs((areaCards[0].left+areaCards[1].right)/2-(rect.left+rect.right)/2)<2,'area cards are not centered');
 await go('workshop');await wait(()=>document.querySelector('[data-stardust-area-grid="workshop"]'));assert(document.querySelectorAll('[data-stardust-tool-card]').length===8,'workshop real tool cards missing');
 await go('home');await go('turbulence');await wait(()=>document.querySelector('[data-stardust-area-grid="turbulence"]'));assert(document.querySelectorAll('[data-stardust-tool-card]').length===2&&document.querySelector('[data-stardust-tool-card="activities"]').textContent.includes('游戏'),'roleplay/game cards missing');await go('home');await wait(()=>document.querySelector('[data-stardust-area-card]'));
 const maximum=()=>document.querySelector('[data-window-maximized]'),minimum=()=>field('最小化窗口');await wait(()=>maximum()?.dataset.windowMaximized==='false');failMinimize=true;minimum().click();await wait(()=>document.querySelector('[data-window-control-error]')?.textContent.includes('fixture minimize failure'));assert(minimizeCalls===0,'failed minimize claimed success');minimum().click();await wait(()=>minimizeCalls===1&&!minimum().disabled);assert(!document.querySelector('[data-window-control-error]'),'minimize retry retained old error');ignoreMaximize=true;maximum().click();await wait(()=>maximizeCalls===1&&!maximum().disabled);assert(maximum().dataset.windowMaximized==='false','maximize ACK invented observed state');maximum().click();await wait(()=>maximum().dataset.windowMaximized==='true'&&!maximum().disabled);assert(maximum().getAttribute('aria-label')==='还原窗口','actual maximized state not reflected');holdMaximumRead=true;maximized=false;await emit('tauri://resize',{});await wait(()=>maximumReadRelease);maximized=true;await emit('tauri://resize',{});await pause();maximumReadRelease();maximumReadRelease=null;await pause();assert(maximum().dataset.windowMaximized==='true','late read reset observed maximized state');maximized=false;await emit('tauri://resize',{});await wait(()=>maximum().getAttribute('aria-label')==='最大化窗口');

 await go('settings');await wait(()=>field('接口地址')?.value===originalProvider.base_url);
 assert(initialCatalogRelease,'initial catalog request missing');
 await input('接口地址','https://b.invalid/v1');holdRefresh=true;btn('刷新此连接模型').click();await wait(()=>refreshRelease);
 await input('接口地址','https://c.invalid/v1');refreshRelease();await wait(()=>!btn('正在读取模型…'));
 assert(!modelSpan('model-b'),'stale endpoint refresh shown');btn('刷新此连接模型').click();await wait(()=>modelSpan('model-c'));
 initialCatalogRelease();await pause();await pause();assert(modelSpan('model-c'),'late initial catalog overwrote refresh');
 assert(!(await optionsOf('stardust-model-primary')).some(o=>!o.disabled&&o.text.includes('model-a')),'stale endpoint model selectable');

 failProvider=true;providerRelease=true;btn('保存连接').click();close().click();await wait(()=>typeof providerRelease==='function');
 assert(close().disabled,'close enabled during save');const escaped=new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true});window.dispatchEvent(escaped);assert(escaped.defaultPrevented,'Escape escaped pending save');
 await emit('tauri://close-requested',null);assert(closeCalls===0&&destroyCalls===0,'pending native close not blocked');
 await go('home');await wait(()=>document.querySelector('[data-stardust-workspace]').dataset.stardustWorkspace==='home');await go('settings');
 providerRelease();providerRelease=null;await wait(()=>document.body.textContent.includes('fixture provider failure'));
 assert(!close().disabled&&field('接口地址').value==='https://c.invalid/v1','failed save lost draft/lock');
 btn('保存连接').click();await wait(()=>saved.providers.Alpha.base_url==='https://c.invalid/v1'&&!close().disabled);
 assert(saved.providers.Alpha.model_parameters.retained.max_tokens===1234,'provider overrides lost');
 await input('手动模型 ID','manual-c');btn('登记模型').click();await wait(()=>modelSpan('manual-c'),'manual model registration');
 await input('新连接标识','Added');btn('添加连接').click();await input('接口地址','https://added.invalid/v1');btn('保存连接').click();await wait(()=>saved.providers.Added&&!close().disabled);
 assert(writes.find(p=>p.provider_id==='Added')?.expected_provider===null,'new provider expected snapshot');
 await input('新连接标识','constructor');btn('添加连接').click();await input('接口地址','https://constructor.invalid/v1');btn('保存连接').click();await wait(()=>Object.prototype.hasOwnProperty.call(saved.providers,'constructor')&&!close().disabled);
 assert(writes.find(p=>p.provider_id==='constructor')?.expected_provider===null,'inherited property became expected snapshot');
 await pick('已保存的连接','Alpha');await pause();await wait(()=>modelSpan('manual-c'),'Alpha catalog restore');
 await choose('stardust-model-primary',JSON.stringify(['Alpha','manual-c']));
 document.querySelector('[data-stardust-global-settings] details').open=true;
 await input('默认角色设定','edited chapter draft');await input('每轮最大段数','8');
 saved.stardust.persona='external chapter change';btn('保存全部默认设置').click();await wait(()=>document.body.textContent.includes('fixture Stardust conflict'));
 assert(field('默认角色设定').value==='edited chapter draft','CAS conflict lost draft');
 btn('重新读取配置').click();await wait(()=>field('默认角色设定').value==='external chapter change');
 await choose('stardust-model-primary',JSON.stringify(['Alpha','manual-c']));await input('默认角色设定','persisted chapter');await input('每轮最大段数','8');
 btn('保存全部默认设置').click();await wait(()=>saved.stardust.persona==='persisted chapter'&&!close().disabled);
 assert(saved.stardust.modelPrimary.model==='manual-c'&&saved.stardust.maxBeats===8,'defaults not persisted');
 assert(canonical(saved.stardust.promptPresets)===canonical(prompts)&&saved.stardust.cardImportEnabled&&saved.stardust.futureWorkspace.retained,'chapter/additive settings overwritten');
 assert(JSON.stringify(ownedUnchanged)===JSON.stringify({companion:saved.companion,reason_primary:saved.reason_primary,traveler:saved.traveler,Other:saved.providers.Other}),'unrelated owners changed');
 assert(writes.every(p=>['upsert_provider_config','save_stardust_config'].includes(p.action)),'full-runtime or profile write');

 failClose=true;close().click();await wait(()=>document.querySelector('[data-stardust-close-error]')?.textContent.includes('fixture close failure'));assert(closeCalls===0,'failed close claimed success');close().click();await wait(()=>closeCalls===1);window.remountWorkbench();await wait(()=>document.querySelector('[data-stardust-workspace]').dataset.stardustWorkspace==='home');
 await go('settings');await wait(()=>field('默认角色设定')?.value==='persisted chapter');assert((await optionsOf('已保存的连接')).some(o=>o.value==='Added'),'provider missing after remount');
 await go('conversation');await wait(()=>document.querySelector('[data-stardust-module-view="conversation"] textarea:not(:disabled)'));
 const text=document.querySelector('[data-stardust-module-view="conversation"] textarea');Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(text,'开始测试');text.dispatchEvent(new Event('input',{bubbles:true}));await pause();btn('续写').click();close().click();
 await wait(()=>document.querySelector('[data-stardust-frame]').dataset.conversationNavigationLocked==='true');
 assert(closeCalls===1&&Array.from(document.querySelectorAll('[data-stardust-navigation]')).every(e=>e.disabled)&&document.querySelector('[data-conversation-navigation="back"]').disabled,'busy navigation/back/close bypass');
 await emit('tauri://close-requested',null);assert(destroyCalls===0,'busy chapter native close bypass');
 const escape=new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true});window.dispatchEvent(escape);assert(escape.defaultPrevented,'busy chapter Escape bypass');
 await emit('object-event',{id:'terminal',source:'engine.stardust.conversation',status:'finished',correlation_id:lastTurn,payload:{owner:'stardust',subsystem:'conversation',surface_mode:'stardust',session_id:'stardust.default'}});
 await wait(()=>!document.querySelector('[data-conversation-navigation="back"]').disabled);await go('settings');await wait(()=>document.querySelector('[data-stardust-workspace]').dataset.stardustWorkspace==='settings');
 // MCP servers: add one, see it connect with a skipped tool, disable, edit and delete it.
 const mcp=()=>document.querySelector('[data-stardust-mcp-servers]'),card=id=>document.querySelector('[data-stardust-mcp-server="'+id+'"]');
 const inMcp=text=>Array.from(mcp().querySelectorAll('button')).find(b=>b.textContent.trim()===text);
 await wait(()=>mcp()&&inMcp('新建 MCP 服务器')&&!inMcp('新建 MCP 服务器').disabled,'the MCP section did not load');
 inMcp('新建 MCP 服务器').click();await wait(()=>field('MCP 服务器标识'));
 await input('MCP 服务器标识','files');await input('MCP 服务器名称','Files');await input('MCP 命令','npx');await input('MCP 命令参数','-y\\n@scope/server-files\\n');
 inMcp('添加环境变量').click();await wait(()=>field('环境变量名 1'));await input('环境变量名 1','GITHUB_TOKEN');await input('环境变量来源 1','ELAINA_GITHUB_TOKEN');
 inMcp('添加 MCP 服务器').click();
 await wait(()=>card('files')?.dataset.mcpHealth==='degraded','the new MCP server did not settle through polling');
 assert(canonical(mcpWrites[0])===canonical({action:'stardust_mcp_server_create',id:'files',server:{name:'Files',enabled:true,timeoutSeconds:60,transport:{kind:'stdio',command:'npx',args:['-y','@scope/server-files'],cwd:null,env:[{name:'GITHUB_TOKEN',from:'ELAINA_GITHUB_TOKEN'}]}}}),'the MCP create payload is wrong: '+JSON.stringify(mcpWrites[0]));
 assert(card('files').textContent.includes('部分可用 · 1 个工具')&&card('files').textContent.includes('1 个工具无法使用')&&card('files').textContent.includes('linked'),'status, tool count or skipped tool missing');
 field('启用 MCP 服务器 Files').click();await wait(()=>card('files')?.dataset.mcpHealth==='disabled','disabling did not save');
 assert(mcpWrites[1].action==='stardust_mcp_server_save'&&mcpWrites[1].expected_revision===1&&mcpWrites[1].server.enabled===false,'the disable payload is wrong');
 Array.from(card('files').querySelectorAll('button')).find(b=>b.textContent.trim()==='编辑').click();await wait(()=>field('MCP 服务器名称')?.value==='Files'&&field('MCP 命令参数').value==='-y\\n@scope/server-files');
 await pick('MCP 连接方式','http');await wait(()=>field('MCP 地址'));await input('MCP 地址','https://mcp.example.com/mcp');await input('MCP 令牌环境变量','REMOTE_TOKEN');
 field('保存后连接').click();await pause();inMcp('保存 MCP 服务器').click();
 await wait(()=>mcpWrites.length===3&&card('files')?.dataset.mcpHealth==='degraded','the edited server did not reconnect');
 assert(canonical(mcpWrites[2])===canonical({action:'stardust_mcp_server_save',id:'files',expected_revision:2,server:{name:'Files',enabled:true,timeoutSeconds:60,transport:{kind:'http',url:'https://mcp.example.com/mcp',bearerTokenFrom:'REMOTE_TOKEN'}}}),'the MCP edit payload is wrong: '+JSON.stringify(mcpWrites[2]));
 Array.from(card('files').querySelectorAll('button')).find(b=>b.textContent.trim()==='重新连接').click();await wait(()=>mcpWrites.at(-1).action==='stardust_mcp_server_refresh'&&card('files')?.dataset.mcpHealth==='degraded');
 Array.from(card('files').querySelectorAll('button')).find(b=>b.textContent.trim()==='删除').click();await pause();
 Array.from(card('files').querySelectorAll('button')).find(b=>b.textContent.trim()==='确认删除').click();
 await wait(()=>!card('files')&&mcp().textContent.includes('还没有 MCP 服务器'),'the MCP server was not deleted');
 assert(canonical(mcpWrites.at(-1))===canonical({action:'stardust_mcp_server_delete',id:'files',expected_revision:3}),'the MCP delete payload is wrong');
 assert(historyReads===0,'Stardust accessed Lumos daily history');const evidence=document.createElement('pre');evidence.id='evidence';evidence.textContent=JSON.stringify({passed:true,writes:writes.length,frame:frameMetrics,window:{minimizeCalls,maximizeCalls,historyReads},checks:['MCP servers are added, polled while connecting, disabled, edited to HTTP, reconnected and deleted with exact payloads','real App router and host CSS','single clipped full-width frame without permanent product sidebar','centered two-area home and actual tool/game cards','compact genuine header menu with no Lumos history read/route','native minimize failure/retry and observed maximize/resize state fences','provider-only compare-and-swap write/error/retry','new provider null snapshot and shared overrides','endpoint and initial catalog races','manual model selection','defaults conflict/edit/readback/remount','presets and unrelated owner preservation','save close/native/Escape lock and retained draft through home navigation','managed close failure/retry preserves actual caller lifetime','real chapter busy menu/area/back/close navigation and terminal release']});document.body.append(evidence);
})().catch(error=>{const evidence=document.createElement('pre');evidence.id='evidence';evidence.textContent=JSON.stringify({passed:false,error:String(error),status:document.querySelector('[data-stardust-global-settings] [role="status"]')?.textContent});document.body.append(evidence)});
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
      "--virtual-time-budget=16000", "--window-size=1200,950", "--dump-dom", `http://127.0.0.1:${server.address().port}/`], { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] });
    child.stdout.on("data", (bytes) => output += bytes); child.stderr.on("data", (bytes) => errors += bytes);
    child.on("error", fail);
    const timer = setTimeout(() => { child.kill(); fail(new Error("Rendered workbench browser timeout")); }, 45000);
    child.on("close", (code) => { clearTimeout(timer); code === 0 ? done() : fail(new Error(`Browser exit ${code}`)); });
  });
  const match = output.match(/<pre id="evidence">([^<]+)<\/pre>/);
  if (!match) throw new Error("No rendered workbench evidence: " + errors.slice(-1200));
  const result = JSON.parse(match[1].replaceAll("&amp;", "&").replaceAll("&quot;", '"').replaceAll("&gt;", ">").replaceAll("&lt;", "<"));
  console.log(JSON.stringify({ ...result, productionCss: cssName, productionStyles: cssNames }, null, 2));
  if (!result.passed) throw new Error(result.error);
} finally {
  if (server) await new Promise((done) => server.close(done));
  for (const dir of [fixture, profile]) try { rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 }); } catch {}
}
