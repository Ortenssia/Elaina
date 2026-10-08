import { readFileSync, readdirSync, writeFileSync, mkdtempSync, existsSync, rmSync } from "node:fs";
import { resolve, join, sep, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { build } from "vite";

// Execute the real App router, the hub view, its hook and the command bus.
// Only native transport and an in-memory hub backend are deterministic.
const web = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "elaina-stardust-hub-"));
const profile = mkdtempSync(join(tmpdir(), "elaina-stardust-hub-browser-"));
const source = (file) => JSON.stringify(join(web, "src", file).replaceAll("\\", "/"));
const browser = process.env.ELAINA_TEST_BROWSER || (process.platform === "win32"
  ? join(process.env["ProgramFiles(x86)"], "Microsoft/Edge/Application/msedge.exe") : "chromium");
const assets = join(web, "dist/assets");
const cssName = readFileSync(join(web, "dist/index.html"), "utf8").match(/<link[^>]+href="\/assets\/([^"/]+\.css)"/)?.[1];
if (!cssName) throw new Error("Build the production Web CSS before running the rendered hub test");
const cssNames = [cssName, ...readdirSync(assets).filter((name) => name.endsWith(".css") && name !== cssName).sort()];
const css = cssNames.map((name) => readFileSync(join(assets, name), "utf8")).join("\n");
writeFileSync(join(fixture, "index.html"), `<html><head><meta charset="utf-8"><link rel="stylesheet" href="/production.css"><script>
window.__ELAINA_WINDOW_ID__='platform';
window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'platform'},currentWebview:{label:'platform'}},invoke:async()=>{throw Error('unexpected early native call')},transformCallback:()=>1,unregisterCallback:()=>{}};
</script></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>`);
writeFileSync(join(fixture, "entry.tsx"), `
import React from'react';import{createRoot}from'react-dom/client';
import App from ${source("App.tsx")};import{modelCatalogSourceId}from ${source("Service/settings/modelCatalogState.ts")};
import {DEFAULT_STARDUST_CHAT_DISPLAY} from ${source("Service/stardustWorkspaceTypes.ts")};
const copy=v=>structuredClone(v),assert=(v,m)=>{if(!v)throw Error(m)},pause=()=>new Promise(r=>setTimeout(r,20));
const wait=async(fn,message='condition timeout')=>{await pause();for(let i=0;i<180;i++){if(fn())return;await pause()}throw Error(message+' '+String(fn))};
const selectTrigger=target=>typeof target==='string'?Array.from(document.querySelectorAll('[data-name="'+target+'"],[role="combobox"][aria-label="'+target+'"]')).find(e=>!e.closest('[hidden]'))??null:target;
const pick=async(target,value)=>{const t=selectTrigger(target);if(!t)throw Error('missing select '+target);if(t.dataset.state!=='open')t.click();let option;for(let i=0;i<90&&!option;i++){await pause();option=Array.from(document.querySelectorAll('[role="option"]')).find(o=>o.dataset.value===value)}if(!option)throw Error('missing option '+value+' in '+target);option.click();await pause()};
const callbacks=new Map(),listeners=new Map(),commands=[],checks=[],browserErrors=[];
let nextId=0,serial=0,clock=0,mergeConflicts=true;
const stamp=()=>new Date(Date.UTC(2026,9,7,0,0,++clock)).toISOString();
const provider={api_type:'openai_chat',base_url:'https://fixture.invalid/v1',api_key:'fixture-key',timeout_seconds:60,max_tokens:3000,temperature:0.5};
const saved={providers:{Alpha:provider},companion:{session_id:'lumos',voice_thoughts:true},reason_primary:{provider:'Alpha',model:'lumos'},
 stardust:{modelPrimary:{provider:'Alpha',model:'chapter'},persona:'chapter persona',modelBackup:null,voiceEnabled:false,director:{pace:'natural',initiative:'natural',narration:'light',perspective:'third_person',allowUserActions:false},maxBeats:4,speechLookahead:2,worldBookMaxEntries:6,worldBookMaxChars:1800,styleExampleMax:2,cardImportEnabled:true,promptPresets:{enabled:false,selectedPresetId:'',presets:[],preferCharacterPrompts:false},
 workbench:{chat:{defaultModels:[],systemPrompt:'',maxContextMessages:40},translation:{defaultModels:[],sourceLanguage:'auto',targetLanguage:'zh'},drawing:{defaultModel:null},hub:{maxParallelRuns:2,turnTimeoutMinutes:60}}}};
const manifest=(protocol,pkg,version,provider,settings)=>({protocol,args:[],install:{package:pkg,version,integrity:'sha512-'+'A'.repeat(86)+'==',entry:'dist/index.js',node:['>=22.0.0']},detect:{command:pkg.split('/').pop(),package:pkg,versionArgs:[],tested:'='+version},executable:null,login:{preferred:provider?'provider':'own',own:true,provider},settings});
const worker=(id,name,m)=>({id,name,preset:true,manifest:m,revision:null,choice:{enabled:false,login:'own',route:null,settings:{}},installation:null,probe:null,installing:false});
const workers=new Map([
 ['pi',worker('pi','Pi',manifest('pi_rpc','@earendil-works/pi-coding-agent','1.0.0',{kind:'pi_models',apis:['openai_chat']},[{id:'reasoning',name:'思考强度',choices:['low','high']}]))],
 ['claude-code',worker('claude-code','Claude Code',manifest('acp','@agentclientprotocol/claude-agent-acp','0.86.0',null,[{id:'model',name:'模型',choices:[]}]))],
 ['codex',worker('codex','Codex',manifest('acp','@agentclientprotocol/codex-acp','2.1.1',null,[{id:'model',name:'模型',choices:[]}]))],
]);
const tasks=new Map(),runs=new Map(),rows=new Map(),inbox=new Map();
const overview=t=>{const own=[...runs.values()].filter(r=>r.taskId===t.id).sort((a,b)=>a.attempt-b.attempt),latest=own[own.length-1]??null;
 const status=t.closed??(!latest||latest.status==='queued'?'queued':latest.status==='waiting'?'needs_input':latest.status==='settled'?'review':['running','starting'].includes(latest.status)?'running':latest.status==='failed'?'failed':'stopped');return{task:copy(t),status,latestRun:latest&&copy(latest)}};
const detail=id=>{const t=tasks.get(id);const own=[...runs.values()].filter(r=>r.taskId===id).sort((a,b)=>a.attempt-b.attempt);return{overview:overview(t),runs:copy(own),inbox:[...inbox.values()].filter(i=>i.taskId===id).map(copy),liveRuns:own.filter(r=>r.status!=='cancelled').map(r=>r.id),checkingRuns:[]}};
const envelope=payload=>({id:'evt.'+(++serial),source:'service.stardust.hub',target:'ui.frontend',kind:'output_delta',status:'delta',payload:{owner:'stardust',workspace:'hub',...payload}});
const emit=async(event,payload)=>{for(const[id,args]of Array.from(listeners))if(args.event===event)await callbacks.get(args.handler)?.({event,id,payload})};
const send=async payload=>{await emit('object-event',envelope(payload));await pause()};
const bump=async r=>{r.revision++;r.updatedAt=stamp();const t=tasks.get(r.taskId);t.updatedAt=stamp();await send({event:'hub_run',run:copy(r)});await send({event:'hub_task',task:overview(t)})};
const row=(r,event)=>{const list=rows.get(r.id)??[];const next={seq:++r.seq,turnId:r.currentTurnId,event,createdAt:stamp()};list.push(next);rows.set(r.id,list);return next};
const addRows=async(r,...events)=>{const written=events.map(e=>row(r,e));await send({event:'hub_run_event',runId:r.id,events:copy(written)})};
const text=async(r,delta)=>{const list=rows.get(r.id)??[],last=list[list.length-1];let target;if(last&&last.event.kind==='text'&&last.turnId===r.currentTurnId){last.event.text+=delta;target=last}else target=row(r,{kind:'text',text:delta});await send({event:'hub_run_text',runId:r.id,seq:target.seq,turnId:target.turnId,delta,length:target.event.text.length})};
const settle=async(r,summary)=>{await addRows(r,{kind:'settled',stopReason:'end_turn'});r.status='settled';r.result={summary,diff:{files:2,insertions:10,deletions:1},acceptance:[{command:'cargo test',exitCode:0,output:'test result: ok',durationMs:900}]};await bump(r)};
const startRun=async(taskId,pluginId,resumeOf)=>{const t=tasks.get(taskId),attempt=[...runs.values()].filter(r=>r.taskId===taskId).length+1,time=stamp();
 const r={id:'run.'+(++serial),taskId,attempt,pluginId,resumeOf,status:'queued',revision:1,seq:0,worktree:null,nativeSessionId:null,processGeneration:null,currentTurnId:null,result:null,error:null,logBytes:0,truncated:false,createdAt:time,updatedAt:time,endedAt:null};runs.set(r.id,r);
 setTimeout(async()=>{r.status='running';r.worktree={path:'E:/hub/worktrees/'+r.id,branch:'stardust/hub/'+r.id,baseCommit:'abc123'};r.processGeneration='gen.'+r.id;r.nativeSessionId='native.'+r.id;r.currentTurnId='turn.'+(++serial);await bump(r);
  await addRows(r,{kind:'prompt',text:t.goal});await text(r,'Planning ');await text(r,'the fix');
  if(t.title.includes('hold'))return;
  await addRows(r,{kind:'tool_start',callId:'c1',tool:'Write src/lib.rs',input:'{"path":"src/lib.rs"}'});
  const item={id:'inbox.'+(++serial),taskId,runId:r.id,turnId:r.currentTurnId,processGeneration:r.processGeneration,requestId:1,kind:'permission',request:{title:'Write src/lib.rs',detail:'Permission for Write src/lib.rs',options:[{id:'allow',name:'Allow',kind:'allow_once'},{id:'reject',name:'Reject',kind:'reject_once'}],allowText:false},status:'pending',revision:1,answer:null,createdAt:stamp(),settledAt:null};
  inbox.set(item.id,item);await addRows(r,{kind:'inbox',itemId:item.id,itemKind:'permission'});r.status='waiting';await bump(r);await send({event:'hub_inbox',item:copy(item)});
 },30);return copy(r)};
window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:(_event,id)=>listeners.delete(id)};
window.__TAURI_INTERNALS__.transformCallback=fn=>{const id=++nextId;callbacks.set(id,fn);return id};window.__TAURI_INTERNALS__.unregisterCallback=id=>callbacks.delete(id);
window.__TAURI_INTERNALS__.invoke=async(name,args)=>{
 if(name==='plugin:event|listen'){const id=++nextId;listeners.set(id,args);return id}if(name==='plugin:event|unlisten'){listeners.delete(args.eventId);return}
 if(name==='plugin:window|is_maximized')return false;if(name==='plugin:window|close'||name==='plugin:window|destroy')return;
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
 if(p.scope==='model_catalog')return ok({version:1,providers:{Alpha:{host:'fixture.invalid',endpoint:provider.base_url,source_id:await modelCatalogSourceId(provider),status:'ok',models:[{id:'text',source:'manual',capabilities:[],confidence:'unknown'}]}}});
 if(p.scope==='stardust_hub_workers')return ok([...workers.values()].map(copy));
 if(p.scope==='stardust_hub_tasks')return ok([...tasks.values()].map(overview).sort((a,b)=>b.task.updatedAt.localeCompare(a.task.updatedAt)));
 if(p.scope==='stardust_hub_task')return tasks.has(p.task_id)?ok(detail(p.task_id)):fail('no task');
 if(p.scope==='stardust_hub_run_events')return ok(copy((rows.get(p.run_id)??[]).filter(e=>e.seq>p.after_seq).slice(0,p.limit)));
 if(p.scope==='stardust_hub_inbox')return ok([...inbox.values()].filter(i=>i.status==='pending').map(copy));
 if(p.action==='stardust_hub_worker_save'||p.action==='stardust_hub_worker_custom_save'){
  const w=workers.get(p.plugin_id)??{id:p.plugin_id,name:p.custom.name,preset:false,manifest:copy(p.custom.manifest),revision:null,choice:null,installation:null,probe:null,installing:false};
  assert(w.revision===p.expected_revision,'stale plugin revision');w.choice=copy(p.choice);w.revision=(w.revision??0)+1;workers.set(w.id,w);return ok(copy(w))}
 if(p.action==='stardust_hub_worker_install'){const w=workers.get(p.plugin_id);w.revision=(w.revision??0)+1;w.installing=true;
  setTimeout(async()=>{w.installing=false;w.installation={version:w.manifest.install.version,directory:'E:/Plugins/HubWorkers/'+w.id+'/'+w.manifest.install.version,installedAt:stamp()};w.probe={health:'supported',source:'managed',version:w.manifest.install.version,detail:null,resume:true,checkedAt:stamp()};w.revision++;await send({event:'hub_worker',worker:copy(w)})},120);return ok(copy(w))}
 if(p.action==='stardust_hub_worker_probe'){const w=workers.get(p.plugin_id);w.probe={health:'degraded',source:'system',version:'2.2.0',detail:'版本 2.2.0 未经测试',resume:true,checkedAt:stamp()};w.revision=(w.revision??0)+1;return ok(copy(w))}
 if(p.action==='stardust_hub_task_create'){const time=stamp(),t={id:'task.'+(++serial),revision:1,...copy(p.task),closed:null,merged:null,createdAt:time,updatedAt:time};tasks.set(t.id,t);return ok(overview(t))}
 if(p.action==='stardust_hub_run_start'){assert(workers.get(p.plugin_id)?.choice?.enabled,'plugin not enabled');tasks.get(p.task_id).revision++;return ok(await startRun(p.task_id,p.plugin_id,p.resume_of))}
 if(p.action==='stardust_hub_inbox_answer'){const item=inbox.get(p.item_id);assert(item.status==='pending'&&item.revision===p.expected_revision,'stale answer');item.status='answered';item.revision++;item.answer=copy(p.answer);item.settledAt=stamp();const r=runs.get(item.runId);r.status='running';
  setTimeout(async()=>{await send({event:'hub_inbox',item:copy(item)});await bump(r);await addRows(r,{kind:'tool_end',callId:'c1',outcome:'succeeded',output:'wrote src/lib.rs'});await text(r,'Done.');await settle(r,'Done.')},30);return ok(copy(item))}
 if(p.action==='stardust_hub_run_prompt'){const r=runs.get(p.run_id);assert(r.revision===p.expected_revision&&r.status==='settled','stale follow-up');r.status='running';r.currentTurnId='turn.'+(++serial);
  setTimeout(async()=>{await bump(r);await addRows(r,{kind:'prompt',text:p.text});await text(r,'Follow-up handled.');await settle(r,'Follow-up handled.')},30);return ok(copy(r))}
 if(p.action==='stardust_hub_task_merge'){const t=tasks.get(p.task_id);assert(t.revision===p.expected_revision,'stale merge');if(mergeConflicts){mergeConflicts=false;return ok({outcome:'conflicts',files:['src/lib.rs']})}
  t.closed='done';t.merged={runId:p.run_id,commit:'feedface0123456789',mergedAt:stamp()};t.revision++;t.updatedAt=stamp();return ok({outcome:'merged',commit:t.merged.commit,task:overview(t)})}
 if(p.action==='stardust_hub_run_cancel'){const r=runs.get(p.run_id);assert(r.revision===p.expected_revision,'stale cancel');r.status='cancelled';r.endedAt=stamp();await bump(r);return ok(copy(r))}
 if(p.action==='stardust_hub_task_discard'){const t=tasks.get(p.task_id);assert(t.revision===p.expected_revision,'stale discard');t.closed='discarded';t.revision++;t.updatedAt=stamp();return ok(overview(t))}
 if(p.action==='stardust_hub_task_delete'){const t=tasks.get(p.task_id);assert(t.revision===p.expected_revision&&t.closed,'delete open task');tasks.delete(t.id);return ok({success:true})}
 return fail('unexpected '+(p.scope??p.action));
 }catch(error){return fail(String(error.message??error))}
};
createRoot(document.getElementById('root')).render(<App/>);
const nav=id=>document.querySelector('[data-stardust-navigation="'+id+'"]'),field=label=>Array.from(document.querySelectorAll('[aria-label="'+label+'"]')).find(e=>!e.closest('[hidden]'));
const go=async id=>{await wait(()=>document.querySelector('[data-stardust-area-card="workshop"]')||nav(id),'platform home');if(!nav(id)){document.querySelector('[data-stardust-area-card="workshop"]').click();await wait(()=>nav(id),'workshop rail')}nav(id).click();await pause()};
const root=()=>document.querySelector('[data-stardust-hub]'),btn=(text,scope=root())=>Array.from(scope?.querySelectorAll('button')??[]).find(b=>!b.closest('[hidden]')&&b.textContent.trim()===text);
const card=id=>document.querySelector('[data-hub-worker="'+id+'"]');
const input=async(label,value)=>{const e=field(label);assert(e,'missing '+label);const type=e.tagName==='TEXTAREA'?HTMLTextAreaElement:HTMLInputElement;Object.getOwnPropertyDescriptor(type.prototype,'value').set.call(e,value);e.dispatchEvent(new Event('input',{bubbles:true}));await pause()};
const actions=name=>commands.filter(c=>c.payload.action===name),reads=scope=>commands.filter(c=>c.payload.scope===scope);
const transcript=()=>document.querySelector('[data-hub-transcript]')?.textContent??'';
window.addEventListener('error',e=>browserErrors.push(String(e.error??e.message)));window.addEventListener('unhandledrejection',e=>browserErrors.push(String(e.reason)));
(async()=>{
 await go('hub');await wait(()=>root()&&!root().textContent.includes('正在读取编码中枢'),'hub view');
 document.querySelector('[data-hub-tab="workers"]').click();await wait(()=>card('pi')&&card('codex'));
 assert(card('pi').dataset.hubHealth==='unchecked'&&card('pi').textContent.includes('尚未检查'),'unchecked preset shown as checked');
 field('启用 Codex').click();await wait(()=>actions('stardust_hub_worker_save').length===1);
 const enable=actions('stardust_hub_worker_save')[0].payload;assert(enable.plugin_id==='codex'&&enable.expected_revision===null&&enable.choice.enabled===true&&enable.choice.login==='own','enabling codex sent the wrong choice');
 await pick('Pi 的登录方式','provider');await wait(()=>selectTrigger('hub-worker-route-pi'),'provider route select');
 await pick('hub-worker-route-pi',JSON.stringify(['Alpha','text']));await pick('Pi 的思考强度','high');
 btn('保存设置',card('pi')).click();await wait(()=>actions('stardust_hub_worker_save').length===2);
 const pi=actions('stardust_hub_worker_save')[1].payload;assert(JSON.stringify(pi.choice)===JSON.stringify({enabled:false,login:'provider',route:{provider:'Alpha',model:'text'},settings:{reasoning:'high'}}),'pi provider choice was wrong: '+JSON.stringify(pi.choice));
 checks.push('plugin choices: enable, provider route and settings saved exactly');
 btn('安装 0.86.0',card('claude-code')).click();await wait(()=>card('claude-code').textContent.includes('正在安装'));
 await wait(()=>card('claude-code').dataset.hubHealth==='supported'&&card('claude-code').textContent.includes('托管安装'),'install outcome event');
 btn('检查',card('codex')).click();await wait(()=>card('codex').dataset.hubHealth==='degraded'&&card('codex').textContent.includes('未经测试'));
 btn('添加自定义 ACP 插件').click();await wait(()=>field('自定义插件标识'),'custom plugin form');await input('自定义插件标识','mine');await input('自定义插件名称','My agent');await input('自定义插件可执行文件','E:/agents/mine.exe');await input('自定义插件参数','acp\\n--quiet');
 btn('添加自定义插件').click();await wait(()=>card('mine'));const customSave=actions('stardust_hub_worker_custom_save')[0].payload;
 assert(customSave.custom.manifest.executable==='E:/agents/mine.exe'&&JSON.stringify(customSave.custom.manifest.args)==='["acp","--quiet"]'&&customSave.choice.enabled,'custom plugin saved wrongly');
 checks.push('background install reported by a hub_worker event','probe shows untested versions','custom ACP plugin saved with its executable and arguments');

 document.querySelector('[data-hub-tab="tasks"]').click();await wait(()=>btn('新任务'),'tasks tab');btn('新任务').click();await wait(()=>document.querySelector('[data-hub-task-form]'));
 await input('任务标题','Fix the parser');await input('任务目标','  Fix the parser\\nkeep tests ');await input('仓库目录','E:/repo');await input('验收命令','cargo test\\n\\n  npm test ');
 await pick('任务的编码插件','codex');btn('创建并开始').click();
 await wait(()=>actions('stardust_hub_run_start').length===1&&document.querySelector('[data-hub-detail]'),'task started');
 const created=actions('stardust_hub_task_create')[0].payload.task;assert(created.goal==='Fix the parser\\nkeep tests'&&JSON.stringify(created.acceptance)==='["cargo test","npm test"]'&&created.baseRef==='main','task draft sent wrongly');
 await wait(()=>transcript().includes('Planning the fix'),'streamed text');await wait(()=>document.querySelector('[data-hub-inbox] [data-hub-option="allow"]'),'inbox request');
 await wait(()=>document.querySelector('[data-hub-status]').dataset.hubStatus==='needs_input'&&document.querySelector('[data-hub-inbox-count]'),'waiting task not shown as needing input');
 checks.push('creating a task starts its first run with the raw goal and trimmed acceptance lines','text deltas stream into the transcript','a permission request shows in the inbox and the task needs input');
 const run=[...runs.values()][0],before=reads('stardust_hub_run_events').length;
 await send({event:'hub_run_text',runId:run.id,seq:99,turnId:run.currentTurnId,delta:'gap',length:40});await wait(()=>reads('stardust_hub_run_events').length>before,'a gap in the text did not reread the transcript');
 assert(!transcript().includes('gap'),'a misaligned delta was shown');checks.push('a text delta that does not line up rereads the transcript');
 document.querySelector('[data-hub-option="allow"]').click();await wait(()=>actions('stardust_hub_inbox_answer').length===1);
 const answer=actions('stardust_hub_inbox_answer')[0].payload;assert(answer.expected_revision===1&&answer.answer.optionId==='allow','answer sent wrongly');
 await wait(()=>document.querySelector('[data-hub-diff]')&&document.querySelector('[data-hub-acceptance="passed"]'),'settled result');
 assert(document.querySelector('[data-hub-diff]').textContent.includes('2 个文件')&&document.querySelector('[data-hub-inbox]').dataset.hubInboxStatus==='answered','result or answered request missing');
 assert(document.querySelector('[data-hub-tool-outcome="succeeded"]'),'tool end not folded into its start');
 checks.push('answering records the exact option and revision','the settled run shows its diff and passing acceptance command','tool ends fold into their starts');
 await input('追问内容','  also add a test ');btn('发送追问').click();await wait(()=>actions('stardust_hub_run_prompt').length===1);
 assert(actions('stardust_hub_run_prompt')[0].payload.text==='  also add a test ','follow-up text was altered');await wait(()=>transcript().includes('Follow-up handled.'),'follow-up reply');
 checks.push('follow-up turns keep the raw text and stream their reply');
 await wait(()=>btn('合并到 main'));btn('合并到 main').click();await wait(()=>document.querySelector('[data-hub-merge-report="conflicts"]'),'conflict report');
 assert(document.querySelector('[data-hub-merge-report="conflicts"]').textContent.includes('src/lib.rs'),'conflict files missing');
 btn('合并到 main').click();await wait(()=>document.querySelector('[data-hub-status]')?.dataset.hubStatus==='done'&&document.querySelector('[data-hub-merged]'),'merged task');
 checks.push('a conflicting merge reports its files and changes nothing; the next merge closes the task as done');

 btn('新任务').click();await wait(()=>document.querySelector('[data-hub-task-form]'));await input('任务标题','hold the line');await input('任务目标','Wait');await input('仓库目录','E:/repo');
 await pick('任务的编码插件','mine');btn('创建并开始').click();await wait(()=>transcript().includes('Planning the fix')&&btn('停止运行'),'held run');
 btn('停止运行').click();await wait(()=>actions('stardust_hub_run_cancel').length===1&&document.querySelector('[data-hub-status]')?.dataset.hubStatus==='stopped','stopped run');
 btn('放弃任务').click();await wait(()=>btn('确认放弃'));btn('确认放弃').click();await wait(()=>document.querySelector('[data-hub-status]')?.dataset.hubStatus==='discarded','discarded task');
 btn('删除记录').click();await wait(()=>btn('确认删除'));btn('确认删除').click();await wait(()=>actions('stardust_hub_task_delete').length===1&&!document.querySelector('[data-hub-detail]'));
 assert(document.querySelectorAll('[data-hub-task]').length===1,'deleted task still listed');
 checks.push('stop, discard with confirmation and delete with confirmation');
 await go('settings');await wait(()=>field('同时进行的编码运行数'),'hub settings');assert(field('同时进行的编码运行数').value==='2'&&field('编码每轮最长时间').value==='60','hub defaults not shown');
 checks.push('global settings show the hub limits');
 assert(!browserErrors.length,'browser errors: '+browserErrors.join(' | '));
 const evidence=document.createElement('pre');evidence.id='evidence';evidence.textContent=JSON.stringify({passed:true,checks,commands:commands.length});document.body.append(evidence);
})().catch(error=>{const evidence=document.createElement('pre');evidence.id='evidence';evidence.textContent=JSON.stringify({passed:false,error:String(error),checks,browserErrors,status:root()?.querySelector('[role="status"]')?.textContent,body:(root()?.textContent??document.body.textContent).slice(-1500),lastCommands:commands.slice(-6).map(c=>c.payload.scope??c.payload.action)});document.body.append(evidence)});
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
      "--virtual-time-budget=30000", "--window-size=1280,1000", "--dump-dom", `http://127.0.0.1:${server.address().port}/`], { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] });
    child.stdout.on("data", (bytes) => output += bytes); child.stderr.on("data", (bytes) => errors += bytes);
    child.on("error", fail);
    const timer = setTimeout(() => { child.kill(); fail(new Error("Rendered hub browser timeout")); }, 60000);
    child.on("close", (code) => { clearTimeout(timer); code === 0 ? done() : fail(new Error(`Browser exit ${code}`)); });
  });
  const match = output.match(/<pre id="evidence">([^<]+)<\/pre>/);
  if (!match) throw new Error("No rendered hub evidence: " + errors.slice(-1200));
  const result = JSON.parse(match[1].replaceAll("&amp;", "&").replaceAll("&quot;", '"').replaceAll("&gt;", ">").replaceAll("&lt;", "<"));
  console.log(JSON.stringify({ ...result, productionCss: cssName }, null, 2));
  if (!result.passed) throw new Error(result.error);
} finally {
  if (server) await new Promise((done) => server.close(done));
  for (const dir of [fixture, profile]) try { rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 }); } catch {}
}
