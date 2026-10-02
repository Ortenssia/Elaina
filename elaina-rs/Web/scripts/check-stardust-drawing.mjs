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
const cssName = readdirSync(assets).find((name) => name.endsWith(".css"));
if (!cssName) throw new Error("Build the production Web CSS before running the rendered drawing test");
const css = readFileSync(join(assets, cssName));
writeFileSync(join(fixture, "index.html"), `<html><head><meta charset="utf-8"><link rel="stylesheet" href="/production.css"><script>
window.__ELAINA_WINDOW_ID__='platform';
window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'platform'},currentWebview:{label:'platform'}},invoke:async()=>{throw Error('unexpected early native call')},transformCallback:()=>1,unregisterCallback:()=>{}};
</script></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>`);
writeFileSync(join(fixture, "entry.tsx"), `
import React,{useState}from'react';import{createRoot}from'react-dom/client';
import App from ${source("App.tsx")};import{modelCatalogSourceId}from ${source("Service/settings/modelCatalogState.ts")};
const copy=v=>structuredClone(v),assert=(v,m)=>{if(!v)throw Error(m)},pause=()=>new Promise(r=>setTimeout(r,20));
const wait=async(fn,message='condition timeout')=>{await pause();for(let i=0;i<180;i++){if(fn())return;await pause()}throw Error(message+' '+String(fn))};
const callbacks=new Map(),listeners=new Map(),jobs=new Map(),commands=[];
let serial=0,nextId=0,clock=0,closeCalls=0,startRelease,holdStart=false,imageFail=false,imageTamper='',deleteFail=false,readRelease,holdRead=false,wrongRead=false,listRelease,holdList=false,staleCatalog=false;
const stamp=()=>new Date(Date.UTC(2026,9,2,0,0,++clock)).toISOString();
const provider={api_type:'openai_chat',base_url:'https://fixture.invalid/v1',api_key:'fixture-key',timeout_seconds:60,max_tokens:3000,temperature:0.5};
const unsupported={...provider,api_type:'anthropic',base_url:'https://unsupported.invalid'};
const saved={providers:{Alpha:provider,Beta:unsupported},companion:{session_id:'lumos',voice_thoughts:true},image_primary:{provider:'Alpha',model:'lumos-image'},reason_primary:{provider:'Alpha',model:'lumos'},
 stardust:{modelPrimary:{provider:'Alpha',model:'chapter'},persona:'chapter persona',modelBackup:null,voiceEnabled:false,director:{pace:'natural',initiative:'natural',narration:'light',perspective:'third_person',allowUserActions:false},maxBeats:4,speechLookahead:2,worldBookMaxEntries:6,worldBookMaxChars:1800,styleExampleMax:2,cardImportEnabled:true,promptPresets:{enabled:false,selectedPresetId:'',presets:[],preferCharacterPrompts:false},future:'preserve',workbench:{future:'keep',chat:{defaultModels:[{provider:'Alpha',model:'text'}],systemPrompt:'ordinary',maxContextMessages:40},translation:{defaultModels:[],sourceLanguage:'auto',targetLanguage:'zh'},drawing:{defaultModel:null,future:'keep-drawing'}}}};
const untouched=JSON.stringify({providers:saved.providers,companion:saved.companion,image_primary:saved.image_primary,reason_primary:saved.reason_primary,chapter:saved.stardust.modelPrimary,presets:saved.stardust.promptPresets,chat:saved.stardust.workbench.chat,translation:saved.stardust.workbench.translation});
const png='iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==';
const bytes=Uint8Array.from(atob(png),c=>c.charCodeAt(0)),hash=async()=>Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',bytes)),v=>v.toString(16).padStart(2,'0')).join('');
const makeJob=(prompt='old unfinished',route={provider:'Alpha',model:'image'},options={})=>{const time=stamp(),j={id:'drawing.'+(++serial),prompt,route:copy(route),options:copy(options),status:'queued',seq:0,revision:1,error:null,artifact:null,createdAt:time,updatedAt:time};jobs.set(j.id,j);return j};
const transition=(j,status,error=null,artifact=null)=>{j.status=status;j.error=error;j.artifact=artifact;j.seq++;j.revision++;j.updatedAt=stamp()};
const finish=async j=>{if(j.status==='queued')transition(j,'running');transition(j,'completed',null,{mimeType:'image/png',width:1,height:1,byteLen:bytes.length,contentHash:await hash()})};
const previous=makeJob();transition(previous,'interrupted','restart interrupted');
window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:(_event,id)=>listeners.delete(id)};
window.__TAURI_INTERNALS__.transformCallback=fn=>{const id=++nextId;callbacks.set(id,fn);return id};window.__TAURI_INTERNALS__.unregisterCallback=id=>callbacks.delete(id);
window.__TAURI_INTERNALS__.invoke=async(name,args)=>{
 if(name==='plugin:event|listen'){const id=++nextId;listeners.set(id,args);return id}if(name==='plugin:event|unlisten'){listeners.delete(args.eventId);return}
 if(name==='plugin:window|close'||name==='plugin:window|destroy'){closeCalls++;return}
 assert(name==='dispatch_app_command','unexpected native call '+name);const c=args.command,p=c.payload,ok=payload=>({ok:true,payload}),fail=message=>({ok:false,error:{message}});
 assert(c.source==='ui.frontend'&&c.target==='runtime.elaina','wrong command owner');commands.push(copy(c));
 try{
 if(p.scope==='runtime_config')return ok(copy(saved));if(p.scope==='dialogue_history')return ok([]);
 if(p.scope==='model_catalog'){const result={version:1,providers:{}};for(const[id,savedConnection]of Object.entries(saved.providers)){const connection=staleCatalog&&id==='Alpha'?{...savedConnection,base_url:'https://fixture.invalid/v1'}:savedConnection;result.providers[id]={host:id==='Alpha'?'fixture.invalid':'unsupported.invalid',endpoint:connection.base_url,source_id:await modelCatalogSourceId(connection),status:'ok',models:[{id:'image',source:'manual',capabilities:[],confidence:'unknown'}]};}return ok(result)}
 if(p.scope==='stardust_drawing_jobs'){const result=Array.from(jobs.values()).sort((a,b)=>b.updatedAt.localeCompare(a.updatedAt)||a.id.localeCompare(b.id)).map(copy);if(holdList){holdList=false;return await new Promise(resolve=>listRelease=(failRead=false)=>resolve(failRead?fail('old list failure'):ok(result)))}return ok(result)}
 if(p.scope==='stardust_drawing_job'){const j=jobs.get(p.job_id);if(!j)return fail('drawing missing');const result=copy(j);if(wrongRead){wrongRead=false;result.id='wrong.identity'}if(holdRead){holdRead=false;return await new Promise(resolve=>readRelease=(failRead=false)=>resolve(failRead?fail('old job failure'):ok(result)))}return ok(result)}
 if(p.scope==='stardust_drawing_image'){if(imageFail){imageFail=false;return fail('saved image read failed')}const j=copy(jobs.get(p.job_id));assert(j?.status==='completed','image read not completed');const mode=imageTamper;imageTamper='';if(mode==='id')j.id='wrong.image';if(mode==='hash')j.artifact.contentHash='0'.repeat(64);if(mode==='mime')j.artifact.mimeType='image/jpeg';if(mode==='dimensions')j.artifact.width=2;return ok({job:j,originalBase64:png})}
 if(p.action==='stardust_drawing_start'){
  assert(p.route&&p.route.provider&&p.route.model&&!('thinking_mode'in p.route),'missing or mixed drawing route');
  if(saved.providers[p.route.provider].api_type!=='openai_chat')return fail('drawing unsupported Images API');
  const j=makeJob(p.prompt,p.route,p.options??{}),accepted=copy(j);if(holdStart){holdStart=false;return await new Promise(resolve=>startRelease=()=>resolve(ok(accepted)))}return ok(accepted);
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
const nav=id=>document.querySelector('[data-stardust-navigation="'+id+'"]'),close=()=>document.querySelector('[data-conversation-navigation="close"]'),field=label=>document.querySelector('[aria-label="'+label+'"]');
const root=()=>document.querySelector('[data-stardust-drawing]'),btn=text=>Array.from(root()?.querySelectorAll('button')??[]).find(b=>b.textContent.trim()===text),jobButton=id=>document.querySelector('[data-drawing-job="'+id+'"]');
const selected=()=>document.querySelector('[data-drawing-selected]'),status=()=>selected()?.querySelector('h3')?.textContent;
const input=async(label,value)=>{const e=field(label);assert(e,'missing '+label);const type=e.tagName==='TEXTAREA'?HTMLTextAreaElement:HTMLInputElement;Object.getOwnPropertyDescriptor(type.prototype,'value').set.call(e,value);e.dispatchEvent(new Event('input',{bubbles:true}));await pause()};
const choose=async(e,value)=>{e.value=value;e.dispatchEvent(new Event('change',{bubbles:true}));await pause()};
const actions=name=>commands.filter(c=>c.payload.action===name),reads=scope=>commands.filter(c=>c.payload.scope===scope);
const checks=[],browserErrors=[];window.addEventListener('error',e=>browserErrors.push(String(e.error??e.message)));window.addEventListener('unhandledrejection',e=>browserErrors.push(String(e.reason)));
(async()=>{
 await wait(()=>nav('drawing'));assert(document.querySelectorAll('[data-stardust-navigation]').length===13,'drawing is not a real navigation entry');nav('drawing').click();await wait(()=>jobButton(previous.id)&&Array.from(root()?.querySelectorAll('select[name="stardust-drawing-model"] option')??[]).some(o=>o.value===JSON.stringify(['Alpha','image'])));
 const model=()=>root().querySelector('select[name="stardust-drawing-model"]');assert(model().value==='','Lumos/chapter supplied a hidden drawing default');assert(!model().textContent.includes('文本生成'),'drawing model has chat capability warning');
 assert(status()==='生成已中断'&&actions('stardust_drawing_start').length===0,'recovery replayed old generation');btn('生成图片').click();await wait(()=>root().textContent.includes('请填写绘图描述'));await input('绘图描述','  exact\\n画面  ');btn('生成图片').click();await wait(()=>root().textContent.includes('请明确选择绘图模型'));assert(actions('stardust_drawing_start').length===0&&field('绘图描述').value==='  exact\\n画面  ','empty route reached backend or cleared literal prompt');
 await choose(model(),JSON.stringify(['Beta','image']));btn('生成图片').click();await wait(()=>root().textContent.includes('unsupported Images API'));assert(jobs.size===1&&field('绘图描述').value==='  exact\\n画面  ','unsupported API admitted job or lost draft');
 await choose(model(),JSON.stringify(['Alpha','image']));await input('绘图描述','🌙'.repeat(12001));btn('生成图片').click();await wait(()=>root().textContent.includes('最多 12000'));assert(actions('stardust_drawing_start').length===1,'overlimit Unicode prompt sent');await input('绘图描述','  exact\\n画面  ');
 holdStart=true;btn('生成图片').click();close().click();await wait(()=>startRelease);assert(close().disabled,'start acknowledgement does not lock close');const escape=new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true});window.dispatchEvent(escape);assert(escape.defaultPrevented,'pending start Escape escaped');await emit('tauri://close-requested',null);assert(closeCalls===0,'pending start native close escaped');
 const actual=Array.from(jobs.values()).at(-1),wire=actions('stardust_drawing_start').at(-1).payload;assert(wire.prompt==='  exact\\n画面  '&&Object.keys(wire.options).length===0,'literal prompt/auto options changed');nav('history').click();await wait(()=>document.querySelector('[data-stardust-workspace="history"]'));nav('drawing').click();await pause();assert(field('绘图描述').value==='  exact\\n画面  ','pending draft lost on navigation');
 await finish(actual);btn('刷新记录').click();await wait(()=>jobButton(actual.id)?.textContent.includes('已完成'));imageFail=true;startRelease();startRelease=null;await wait(()=>!close().disabled&&root().textContent.includes('saved image read failed'));assert(status()==='已完成'&&field('绘图描述').value==='','late queued ACK overwrote completed row or failed to clear accepted draft');const startsBeforeRead=actions('stardust_drawing_start').length;
 btn('重新读取图片').click();await wait(()=>root().querySelector('[data-drawing-image]')?.naturalWidth===1,'saved PNG did not decode');assert(actions('stardust_drawing_start').length===startsBeforeRead&&root().querySelector('[data-drawing-image]').src.startsWith('data:image/png;base64,'),'readback retry regenerated or used remote/path image');
 const frame=document.querySelector('[data-stardust-frame]').getBoundingClientRect(),workspace=root().getBoundingClientRect();assert(workspace.bottom<=frame.bottom&&workspace.right<=frame.right,'drawing escaped shared frame');assert(root().querySelector('figcaption').textContent.includes('1 × 1')&&root().querySelector('figcaption').textContent.includes('image/png')&&!root().querySelector('figcaption').textContent.includes(actual.artifact.contentHash),'saved image caption is incomplete or exposes internal hash');assert(root().textContent.includes('应用保持运行')&&root().textContent.includes('重启应用会中断'),'background generation lifecycle unclear');
 checks.push('real drawing navigation and explicit independent model selection','interrupted recovery without provider replay','literal prompt/Unicode bound and omitted automatic options','unsupported API rejection preserves draft and catalog','synchronous pending start close/native/Escape fence with navigation retention','late queued ACK cannot replace completed poll result','real PNG preview hash/dimensions and readback retry without regeneration','drawing/gallery stay within the single platform frame');

 for(const mode of ['id','hash','mime','dimensions']){nav('history').click();await pause();nav('drawing').click();await pause();jobButton(previous.id).click();await pause();imageTamper=mode;jobButton(actual.id).click();await wait(()=>root().textContent.includes('图片读取失败'));assert(!root().querySelector('[data-drawing-image]'),'tampered '+mode+' image exposed');btn('重新读取图片').click();await wait(()=>root().querySelector('[data-drawing-image]')?.naturalWidth===1)}
 assert(actions('stardust_drawing_start').length===startsBeforeRead,'tampered image retry generated again');
 const racing=makeJob('running race');transition(racing,'running');btn('刷新记录').click();await wait(()=>jobButton(racing.id));holdRead=true;jobButton(racing.id).click();await wait(()=>readRelease);await finish(racing);btn('读取任务状态').click();await wait(()=>status()==='已完成');readRelease(true);readRelease=null;await pause();assert(!root().textContent.includes('old job failure')&&status()==='已完成','superseded job failure/stale phase affected current selection');
 holdList=true;btn('刷新记录').click();await wait(()=>listRelease);btn('刷新记录').click();await pause();listRelease(true);listRelease=null;await pause();assert(!root().textContent.includes('old list failure'),'superseded list failure surfaced');
 wrongRead=true;btn('读取任务状态').click();await wait(()=>root().textContent.includes('其他绘图任务'));assert(selected().dataset.drawingSelected===racing.id,'other identity changed selected job');
 const active=makeJob('cancel this');transition(active,'running');btn('刷新记录').click();await wait(()=>jobButton(active.id));jobButton(active.id).click();await wait(()=>status()==='正在生成');btn('停止生成').click();await wait(()=>status()==='已取消'&&!close().disabled);assert(actions('stardust_drawing_cancel').at(-1).payload.job_id===active.id,'cancel targeted other job');
 const immutable=copy(active);transition(active,'running');btn('刷新记录').click();await pause();assert(status()==='已取消','late running result revived cancelled job');jobs.set(active.id,immutable);
 btn('使用此描述再绘制').click();await pause();assert(field('绘图描述').value==='cancel this'&&actions('stardust_drawing_start').length===startsBeforeRead,'retry autostarted');await choose(field('图片尺寸'),'1024x1536');await choose(field('图片质量'),'high');btn('生成图片').click();await wait(()=>jobs.size===5&&!close().disabled);const retried=Array.from(jobs.values()).at(-1);assert(retried.id!==active.id&&retried.options.size==='1024x1536'&&retried.options.quality==='high','retry did not create explicit new job/options');transition(retried,'failed','provider option rejected');btn('刷新记录').click();await wait(()=>status()==='生成失败');assert(root().textContent.includes('provider option rejected'),'provider error hidden');
 deleteFail=true;btn('删除绘图').click();await wait(()=>btn('确认删除绘图'));btn('确认删除绘图').click();await wait(()=>root().textContent.includes('服务未确认删除'));assert(jobs.has(retried.id)&&jobButton(retried.id),'false delete removed row');btn('确认删除绘图').click();await wait(()=>!jobButton(retried.id));assert(!jobs.has(retried.id),'delete did not remove durable job');
 checks.push('wrong ID/hash/MIME/decoded dimensions reject preview without regeneration','superseded read/list failures and identity fences','cancel is owned and terminal state resists stale polling','explicit retry creates a new task with selected size/quality','durable provider error and acknowledged delete retry');

 const generations=actions('stardust_drawing_start').length;window.remountWorkbench();await wait(()=>nav('drawing'));nav('drawing').click();await wait(()=>jobButton(actual.id));assert(!jobButton(retried.id)&&actions('stardust_drawing_start').length===generations,'remount recreated deleted task or replayed generation');jobButton(actual.id).click();await wait(()=>root().querySelector('[data-drawing-image]')?.naturalWidth===1);assert(!close().disabled,'durable job unnecessarily blocks close');
 nav('settings').click();await wait(()=>Array.from(document.querySelectorAll('select[name="stardust-default-drawing-model"] option')).some(o=>o.value===JSON.stringify(['Alpha','image'])));const defaults=()=>document.querySelector('select[name="stardust-default-drawing-model"]');assert(defaults().value==='','default read inherited another owner');await choose(defaults(),JSON.stringify(['Alpha','image']));const save=Array.from(document.querySelectorAll('[data-stardust-global-settings] button')).find(b=>b.textContent.trim()==='保存全部默认设置');assert(save,'defaults save missing');save.click();await wait(()=>saved.stardust.workbench.drawing.defaultModel?.model==='image'&&!close().disabled);
 assert(saved.stardust.workbench.drawing.future==='keep-drawing'&&saved.stardust.workbench.future==='keep'&&saved.stardust.future==='preserve','additive setting properties lost');assert(JSON.stringify({providers:saved.providers,companion:saved.companion,image_primary:saved.image_primary,reason_primary:saved.reason_primary,chapter:saved.stardust.modelPrimary,presets:saved.stardust.promptPresets,chat:saved.stardust.workbench.chat,translation:saved.stardust.workbench.translation})===untouched,'drawing setting changed other owner/defaults');
 window.remountWorkbench();await wait(()=>nav('drawing'));nav('drawing').click();await wait(()=>root()?.querySelector('select[name="stardust-drawing-model"]')?.value===JSON.stringify(['Alpha','image']));assert(actions('stardust_drawing_start').length===generations,'default route generated automatically');
 saved.providers.Alpha.base_url='https://rotated.invalid/v1';staleCatalog=true;const catalogsBefore=reads('model_catalog').length;btn('读取绘图模型').click();await wait(()=>reads('model_catalog').length>catalogsBefore);await wait(()=>!Array.from(model().options).some(o=>!o.disabled&&o.value===JSON.stringify(['Alpha','image'])));assert(model().value===JSON.stringify(['Alpha','image']),'stale catalog reset explicit current choice');staleCatalog=false;btn('读取绘图模型').click();await wait(()=>Array.from(model().options).some(o=>!o.disabled&&o.value===JSON.stringify(['Alpha','image'])));assert(!model().textContent.includes('文本生成'),'rotated drawing catalog picked chat warnings');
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
    const child = spawn(browser, ["--headless=new", "--disable-gpu", "--no-first-run", "--disable-background-networking", "--user-data-dir=" + profile,
      "--virtual-time-budget=24000", "--window-size=1280,1000", "--dump-dom", `http://127.0.0.1:${server.address().port}/`], { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] });
    child.stdout.on("data", (bytes) => output += bytes); child.stderr.on("data", (bytes) => errors += bytes);
    child.on("error", fail);
    const timer = setTimeout(() => { child.kill(); fail(new Error("Rendered drawing browser timeout")); }, 45000);
    child.on("close", (code) => { clearTimeout(timer); code === 0 ? done() : fail(new Error(`Browser exit ${code}`)); });
  });
  const match = output.match(/<pre id="evidence">([^<]+)<\/pre>/);
  if (!match) throw new Error("No rendered drawing evidence: " + errors.slice(-1200));
  const result = JSON.parse(match[1].replaceAll("&amp;", "&").replaceAll("&quot;", '"').replaceAll("&gt;", ">").replaceAll("&lt;", "<"));
  console.log(JSON.stringify({ ...result, productionCss: cssName }, null, 2));
  if (!result.passed) throw new Error(result.error);
} finally {
  if (server) await new Promise((done) => server.close(done));
  for (const dir of [fixture, profile]) try { rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 }); } catch {}
}
