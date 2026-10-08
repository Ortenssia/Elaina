import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, readdirSync, writeFileSync, existsSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createServer } from 'node:http';
import { build } from 'vite';
import { launchTestBrowser } from './lib/playwright-browser.mjs';

const web = join(dirname(fileURLToPath(import.meta.url)), '..');
const source = name => JSON.stringify(join(web, 'src', name).replaceAll('\\', '/'));
const fixture = mkdtempSync(join(tmpdir(), 'elaina-quick-ask-'));
let browser, server;
const errors = [];
try {
  // Use the real native ACL as the window-plugin mock's authority, so rendering
  // cannot silently grant controls that the shipped Quick Ask WebView lacks.
  const windowControls = JSON.parse(readFileSync(join(web, '../crates/tauri/capabilities/platform-window-controls.json'), 'utf8'));
  assert.deepEqual([...windowControls.windows].sort(), ['platform', 'quick_ask'], 'Window control scope must contain only the two Stardust UI windows');
  assert.deepEqual([...windowControls.permissions].sort(), ['core:window:allow-is-maximized', 'core:window:allow-minimize', 'core:window:allow-toggle-maximize'], 'Quick Ask must use only the three observed window-control permissions');
  assert.equal(windowControls.remote, undefined, 'Window controls must not grant remote pages access');
  const assets = join(web, 'dist/assets');
  const css = readdirSync(assets).filter(name => name.endsWith('.css')).map(name => readFileSync(join(assets, name), 'utf8')).join('\n');
  writeFileSync(join(fixture, 'index.html'), `<html><head><meta charset="utf-8"><link rel="stylesheet" href="/production.css"><script>
    const mode=new URL(location.href).searchParams.get('mode')??'quick_ask';window.__ELAINA_WINDOW_ID__=mode;
    window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:mode},currentWebview:{label:mode}},invoke:async()=>{throw Error('unexpected early native call')},transformCallback:()=>1,unregisterCallback:()=>{}};
    </script></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>`);
  writeFileSync(join(fixture, 'entry.tsx'), String.raw`
    import React,{useState}from'react';import{createRoot}from'react-dom/client';
    import App from ${source('App.tsx')};
    import {normalizeStardustConfig} from ${source('Service/tts.ts')};
    import {DEFAULT_STARDUST_CHAT_DISPLAY} from ${source('Service/stardustWorkspaceTypes.ts')};
    const copy=value=>structuredClone(value),check=(value,message)=>{if(!value)throw Error(message)};
    const windowControls=${JSON.stringify(windowControls)};
    const mode=new URL(location.href).searchParams.get('mode')??'quick_ask';
    window.__ELAINA_WINDOW_ID__=mode;
    const settings={models:[{provider:'Fixture',model:'chat',thinking_mode:'disabled'}],systemPrompt:'WRITER PROMPT',maxContextMessages:40,sourceLanguage:'auto',targetLanguage:'zh',tools:['capability.plugin.fixture.run'],maxToolCalls:4};
    const assistant=(id,name)=>({id,name,revision:1,settings:copy(settings),display:copy(DEFAULT_STARDUST_CHAT_DISPLAY),outputDirectory:null});
    const config={providers:{Fixture:{api_type:'openai_chat',base_url:'https://fixture.invalid/v1',api_key:'fixture',timeout_seconds:30,max_tokens:2000,temperature:0.5}},
      stardust:normalizeStardustConfig({modelPrimary:{provider:'',model:''},modelBackup:null,persona:'',voiceEnabled:false,cardImportEnabled:true,
        director:{pace:'natural',initiative:'natural',narration:'light',perspective:'third_person',allowUserActions:false}})};
    const t=window.quickTest={mode,config,catalog:{revision:1,selectedId:'default',assistants:[assistant('default','默认助手'),assistant('writer','写作助手')]},
      commands:[],windowCommands:[],maximized:false,records:new Map(),held:[],holdSend:false,failSend:false,badAck:false,failCreate:false,holdRead:false,failRead:false,readOverride:null,
      failSelect:false,holdSelect:false,holdConfig:false,failHandoff:false,holdAck:false,failAck:false,pending:null,acks:[],ready:0,closes:0,hidden:false};
    let serial=0,callbackId=0;
    const callbacks=new Map(),listeners=new Map(),stamp=()=>new Date(Date.UTC(2026,9,8,0,0,++serial)).toISOString();
    const topic=(id,owner='writer')=>({id,assistantId:owner,purpose:'chat',title:id,settings:copy(settings),revision:1,createdAt:stamp(),updatedAt:stamp(),pinnedPosition:null,openedAt:null,draft:'old draft',selectedRootId:null,exchanges:[]});
    t.records.set('old.history',topic('old.history'));
    t.snapshot=()=>copy({config:t.config,catalog:t.catalog,records:Array.from(t.records.values())});
    t.import=snapshot=>{Object.assign(t.config,copy(snapshot.config));t.catalog=copy(snapshot.catalog);t.records=new Map(snapshot.records.map(item=>[item.id,copy(item)]));};
    t.emit=(event,payload)=>{for(const[id,listener]of Array.from(listeners))if(listener.event===event)callbacks.get(listener.handler)?.({event,id,payload});};
    t.listenerCount=event=>Array.from(listeners.values()).filter(listener=>listener.event===event).length;
    t.request=(id,topicId,assistantId='writer')=>{t.pending={requestId:id,purpose:'chat',assistantId,topicId};t.emit('stardust-chat-handoff',copy(t.pending));};
    t.last=()=>Array.from(t.records.values()).at(-1);
    t.responseEvent=(record,status,text,seq=1)=>{const exchange=record.exchanges.at(-1),answer=exchange.responses[0];
      return {id:'event.'+(++serial),source:'service.stardust.chat',target:'ui.frontend',correlation_id:exchange.id,
        status:status==='completed'?'finished':status==='failed'?'failed':status==='cancelled'?'cancelled':'delta',
        payload:{owner:'stardust',workspace:'chat',event:status==='completed'?'chat_response_finished':status==='failed'?'chat_response_failed':status==='cancelled'?'chat_response_cancelled':'chat_response_delta',topic_id:record.id,exchange_id:exchange.id,response_id:answer.id,provider:answer.route.provider,model:answer.route.model,status,text,seq,revision:record.revision+1}};};
    t.advance=(status,text)=>{const record=t.last(),answer=record.exchanges.at(-1).responses[0],event=t.responseEvent(record,status,text,answer.seq+1);
      Object.assign(answer,{status,text,seq:answer.seq+1});record.revision++;if(status==='completed')record.exchanges.at(-1).selectedResponseId=answer.id;
      t.emit('object-event',event);};
    t.tool=(status='pending_approval',seq=0)=>{const record=t.last(),exchange=record.exchanges.at(-1),answer=exchange.responses[0];
      const call={id:'tool.fixture',callId:'call.fixture',name:'plugin.fixture.run',arguments:'{"text":"hello"}',status,result:status==='completed'?'tool result':'',error:null,seq,createdAt:stamp()};
      t.emit('object-event',{id:'event.'+(++serial),source:'service.stardust.chat',target:'ui.frontend',correlation_id:exchange.id,status:'delta',payload:{owner:'stardust',workspace:'chat',event:'chat_tool_call',topic_id:record.id,exchange_id:exchange.id,response_id:answer.id,tool_call:call,revision:record.revision}});};
    window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:(_event,id)=>listeners.delete(id)};
    window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:mode},currentWebview:{label:mode}},transformCallback:fn=>{callbacks.set(++callbackId,fn);return callbackId;},unregisterCallback:id=>callbacks.delete(id),invoke:async(name,args)=>{
      if(name==='plugin:event|listen'){listeners.set(++callbackId,args);return callbackId;}
      if(name==='plugin:event|unlisten'){listeners.delete(args.eventId);return;}
      if(name.startsWith('plugin:window|')){
        const permission={'plugin:window|is_maximized':'core:window:allow-is-maximized','plugin:window|minimize':'core:window:allow-minimize','plugin:window|toggle_maximize':'core:window:allow-toggle-maximize'}[name];
        check(windowControls.windows.includes(mode)&&permission&&windowControls.permissions.includes(permission),'Native window control denied by real capability: '+mode+' '+name);
        t.windowCommands.push(name);
        if(name==='plugin:window|is_maximized')return t.maximized;
        if(name==='plugin:window|toggle_maximize')t.maximized=!t.maximized;
        return;
      }
      check(name==='dispatch_app_command','Unexpected native call '+name);
      const c=args.command,p=c.payload,ok=payload=>({ok:true,payload}),fail=message=>({ok:false,error:{message}});t.commands.push(copy(c));
      if(c.kind==='window_close'){check(c.target==='window.main'&&p.id==='quick_ask','wrong window close');t.closes++;t.hidden=true;return ok({success:true});}
      check(c.target==='runtime.elaina'&&c.source==='ui.frontend'&&['settings_read','settings_write'].includes(c.kind),'Quick Ask leaked into Companion routing');
      if(p.scope==='runtime_config')return ok(copy(t.config));
      if(p.scope==='model_catalog')return ok({version:1,providers:{}});
      if(p.scope==='stardust_assistants')return ok(copy(t.catalog));
      if(p.scope==='stardust_chat_tool_catalog')return ok([{id:'capability.plugin.fixture.run',name:'Fixture tool',description:'Test tool',source:'plugin',requiresApproval:true}]);
      if(['stardust_assistant_presets','stardust_resources','stardust_knowledgebases','stardust_assistant_tool_grants','stardust_mcp_servers','dialogue_history'].includes(p.scope))return ok([]);
      if(p.scope==='stardust_backup_status')return ok({running:false,lastSuccess:null,lastAttempt:null,error:null,retentionWarning:null,nextDue:null});
      if(p.scope==='global_shortcuts')return ok({shortcuts:[]});
      if(p.scope==='stardust_chat_topics')return ok(Array.from(t.records.values()).map(record=>({...copy(record),exchangeCount:record.exchanges.length,activeResponses:record.exchanges.flatMap(e=>e.responses).filter(r=>['queued','running'].includes(r.status)).length})));
      if(p.scope==='stardust_chat_topic'){
        if(t.failRead){t.failRead=false;return fail('fixture topic read failed');}
        const result=ok(copy(t.readOverride??t.records.get(p.topic_id)));t.readOverride=null;
        if(t.holdRead){t.holdRead=false;return new Promise(resolve=>t.held.push(()=>resolve(result)));}return result;
      }
      if(p.action==='stardust_chat_handoff_ready'){check(t.listenerCount('stardust-chat-handoff')>0,'ready before installed listener');t.ready++;if(t.pending)t.emit('stardust-chat-handoff',copy(t.pending));return ok({pending:!!t.pending});}
      if(p.action==='stardust_chat_handoff_ack'){
        if(t.failAck){t.failAck=false;return fail('fixture ACK failed');}
        const finish=()=>{t.acks.push(p.request_id);if(t.pending?.requestId===p.request_id)t.pending=null;return ok({acknowledged:true});};
        if(t.holdAck){t.holdAck=false;return new Promise(resolve=>t.held.push(()=>resolve(finish())));}return finish();
      }
      if(p.action==='stardust_quick_ask_handoff'){
        if(t.failHandoff){t.failHandoff=false;return fail('fixture platform unavailable');}
        check(t.records.get(p.topic_id)?.assistantId===p.assistant_id,'handoff must reference persisted owner');
        t.pending={requestId:'request.'+(++serial),purpose:'chat',assistantId:p.assistant_id,topicId:p.topic_id};return ok({requestId:t.pending.requestId});
      }
      if(p.action==='stardust_assistants_save'){
        check(mode==='platform','Quick Ask changed global selectedId');if(t.failSelect){t.failSelect=false;return fail('fixture catalog CAS conflict');}
        check(p.expected_revision===t.catalog.revision,'catalog CAS snapshot');t.catalog={...copy(p.catalog),revision:t.catalog.revision+1};
        const result=ok(copy(t.catalog));if(t.holdSelect){t.holdSelect=false;return new Promise(resolve=>t.held.push(()=>resolve(result)));}return result;
      }
      if(p.action==='save_stardust_config'){check(mode==='platform','Quick Ask wrote settings');check(JSON.stringify(p.expected_stardust)===JSON.stringify(t.config.stardust),'raw settings CAS');t.config.stardust=copy(p.stardust);const result=ok({success:true,stardust:copy(p.stardust)});if(t.holdConfig){t.holdConfig=false;return new Promise(resolve=>t.held.push(()=>resolve(result)));}return result;}
      if(p.action==='stardust_chat_create'){
        if(t.failCreate){t.failCreate=false;return fail('fixture create failed');}
        const selected=t.catalog.assistants.find(item=>item.id===p.assistant_id);check(selected&&p.assistant_revision===selected.revision,'missing captured assistant revision');
        check(!Object.hasOwn(p,'settings')&&p.purpose==='chat','frontend invented topic defaults');
        const record=topic('quick.'+(++serial),selected.id);record.settings=copy(selected.settings);record.draft='';t.records.set(record.id,record);return ok(copy(record));
      }
      const record=t.records.get(p.topic_id);
      if(p.action==='stardust_chat_open'){check(record,'missing topic open');return ok({success:true});}
      if(p.action==='stardust_chat_draft'){check(mode==='platform','Quick Ask question leaked into a topic draft');record.draft=p.draft;return ok({success:true});}
      if(p.action==='stardust_chat_send'){
        if(t.failSend){t.failSend=false;return fail('fixture send failed');}
        check(record&&record.exchanges.length===0,'Quick Ask reused a topic');check(p.input.trim()&&p.models[0].model===record.settings.models[0].model,'wrong text/model route');
        const exchange={id:'exchange.'+(++serial),input:p.input,parentResponseId:null,contextSnapshot:{resources:[],collections:[],excerpts:[]},languages:null,selectedResponseId:null,createdAt:stamp(),responses:p.models.map(route=>({id:'response.'+(++serial),route:copy(route),status:'queued',text:'',seq:0,selectedExchangeId:null}))};
        record.exchanges.push(exchange);record.selectedRootId=exchange.id;record.revision++;
        const accepted={topicId:record.id,exchangeId:exchange.id,responseIds:exchange.responses.map(item=>item.id),revision:record.revision,topic:copy(record)};
        if(t.badAck){t.badAck=false;accepted.topic.assistantId='wrong_owner';}
        const result=ok(accepted);if(t.holdSend){t.holdSend=false;return new Promise(resolve=>t.held.push(()=>resolve(result)));}return result;
      }
      if(p.action==='stardust_chat_tool_decision')return ok({success:true});
      if(p.action==='stardust_chat_cancel'){for(const exchange of record.exchanges)for(const answer of exchange.responses)if(['queued','running'].includes(answer.status)){answer.status='cancelled';answer.seq++;}record.revision++;return ok(copy(record));}
      throw Error('Unexpected command '+JSON.stringify(p));
    }};
    if(window.quickSeed){t.import(window.quickSeed.snapshot);t.pending=window.quickSeed.pending??null;Object.assign(t,window.quickSeed.flags??{});}
    function Fixture(){const[key,setKey]=useState(0),[shown,setShown]=useState(true);t.remount=()=>setKey(value=>value+1);t.show=setShown;return shown?<App key={key}/>:null;}
    createRoot(document.getElementById('root')).render(<React.StrictMode><Fixture/></React.StrictMode>);
  `);
  const out = join(fixture, 'dist');
  await build({ root: fixture, configFile: join(web, 'vite.config.ts'), logLevel: 'warn', build: { outDir: out, emptyOutDir: true, rollupOptions: { input: { index: join(fixture, 'index.html') } } } });
  server = createServer((req, res) => {
    const url = new URL(req.url, 'http://localhost');
    if (url.pathname === '/production.css') { res.setHeader('Content-Type', 'text/css'); return res.end(css); }
    const file = resolve(out, '.' + (url.pathname === '/' ? '/index.html' : url.pathname));
    if (!file.startsWith(out + sep) || !existsSync(file)) { res.writeHead(404); return res.end(); }
    res.setHeader('Content-Type', file.endsWith('.js') ? 'application/javascript' : file.endsWith('.css') ? 'text/css' : 'text/html');res.end(readFileSync(file));
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  browser = await launchTestBrowser();
  const origin = `http://127.0.0.1:${server.address().port}/`;
  const quick = await browser.newPage({ viewport: { width: 640, height: 640 } });
  quick.on('pageerror', error => errors.push(String(error)));
  await quick.goto(origin);
  const input = quick.getByRole('textbox', { name: '快速提问内容', exact: true });
  const send = quick.getByRole('button', { name: '提问', exact: true });
  const text = (page, value) => page.waitForFunction(value => document.body.textContent.includes(value), value);
  const commands = (page, action) => page.evaluate(action => window.quickTest.commands.filter(command => command.payload.action === action).map(command => command.payload), action);
  const ready = () => quick.waitForFunction(() => document.querySelector('[data-stardust-quick-ask] [role="status"]')?.textContent.includes('Enter 提问'));
  await input.waitFor();await text(quick, '请先在 Stardust 全局设置中选择快速提问的助手');
  await quick.getByRole('button',{name:'最小化窗口',exact:true}).click();
  await quick.getByRole('button',{name:'最大化窗口',exact:true}).click();
  await quick.getByRole('button',{name:'还原窗口',exact:true}).click();
  await quick.getByRole('button',{name:'最大化窗口',exact:true}).waitFor();
  assert.deepEqual(await quick.evaluate(()=>[...new Set(window.quickTest.windowCommands)].sort()),['plugin:window|is_maximized','plugin:window|minimize','plugin:window|toggle_maximize']);
  assert.equal(await send.isDisabled(), true);
  assert.equal(await quick.locator('[data-stardust-frame]').count(), 0, 'Quick Ask mounted the main platform');
  assert.equal((await commands(quick, 'stardust_chat_open')).length, 0, 'Quick Ask auto reopened history');
  await quick.evaluate(() => { window.quickTest.config.stardust.workbench.quickAsk.assistantId='writer';window.quickTest.emit('quick-ask-config-changed',{}); });
  await ready();assert.match(await quick.locator('header').textContent(), /写作助手/);
  await quick.evaluate(() => { const t=window.quickTest;t.config.stardust.workbench.quickAsk.assistantId='deleted';t.emit('quick-ask-config-changed',{}); });
  await text(quick,'快速提问的助手已不存在');assert.equal(await send.isDisabled(),true);
  await quick.evaluate(() => { const t=window.quickTest;t.config.stardust.workbench.quickAsk.assistantId='writer';t.catalog.assistants[1].settings.models=[];t.emit('quick-ask-config-changed',{}); });
  await text(quick,'此助手尚未设置可用的聊天模型');assert.equal(await send.isDisabled(),true);
  await quick.evaluate(() => { const t=window.quickTest;t.catalog.assistants[1].settings.models=[{provider:'Fixture',model:'chat',thinking_mode:'disabled'}];t.emit('quick-ask-config-changed',{}); });
  await ready();
  await input.fill('保留草稿');
  for (const event of [{ key:'Enter',isComposing:true },{ key:'Enter',keyCode:229 },{ key:'Enter',repeat:true },{ key:'Enter',ctrlKey:true }]) {
    await input.evaluate((node, event) => node.dispatchEvent(new KeyboardEvent('keydown', { ...event,bubbles:true,cancelable:true })), event);
  }
  assert.equal((await commands(quick, 'stardust_chat_create')).length, 0);
  await input.press('Shift+Enter');assert.equal(await input.inputValue(), '保留草稿\n');
  await quick.evaluate(() => { window.quickTest.holdSend=true; });
  await input.fill('  首个问题\n保留原文  ');await input.press('Enter');
  await quick.waitForFunction(() => window.quickTest.held.length===1);
  await input.fill('发送时继续写的下一题');
  await input.press('Enter');
  assert.equal((await commands(quick, 'stardust_chat_create')).length, 1, 'duplicate send escaped mutation lock');
  await quick.evaluate(() => { const t=window.quickTest;t.tool();t.emit('object-event',t.responseEvent(t.last(),'running','ACK 前到达的回答')); });
  // A stale read without the new response anchor must not consume its early tool or text events.
  await quick.evaluate(() => {const t=window.quickTest;t.readOverride={...structuredClone(t.last()),revision:1,exchanges:[],selectedRootId:null};const event=t.responseEvent(t.last(),'completed','wrong anchor');event.payload.response_id='not.the.anchor';t.emit('object-event',event);});
  await quick.evaluate(() => new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
  await quick.evaluate(() => window.quickTest.held.shift()());
  await text(quick, 'ACK 前到达的回答');await quick.getByRole('button',{name:'允许一次',exact:true}).waitFor();
  assert.equal(await input.inputValue(), '发送时继续写的下一题', 'acceptance erased newly typed input');
  const created = await commands(quick, 'stardust_chat_create');assert.equal(created[0].assistant_id, 'writer');assert.equal(created[0].assistant_revision, 1);
  const sends = await commands(quick, 'stardust_chat_send');assert.equal(sends[0].input, '  首个问题\n保留原文  ');
  assert.equal(sends[0].models[0].thinking_mode, 'disabled');assert.equal(sends[0].tools, undefined);
  await quick.getByRole('button',{name:'允许一次',exact:true}).click();assert.equal((await commands(quick,'stardust_chat_tool_decision'))[0].decision,'once');
  await input.press('Escape');await quick.waitForFunction(() => window.quickTest.closes===1);
  assert.equal((await commands(quick,'stardust_chat_cancel')).length,0,'Esc cancelled the answer');
  await quick.evaluate(() => { window.quickTest.tool('completed',1);window.quickTest.advance('completed','隐藏后仍完成的回答');window.quickTest.hidden=false;window.dispatchEvent(new Event('focus')); });
  await text(quick,'隐藏后仍完成的回答');assert.equal(await input.inputValue(),'发送时继续写的下一题');
  await ready();await input.fill('第二个问题');await send.click();await quick.waitForFunction(() => window.quickTest.last().exchanges.length===1&&window.quickTest.records.size===3);
  await quick.waitForFunction(() => document.querySelector('[aria-label="快速提问内容"]').value==='');
  assert.equal((await commands(quick,'stardust_chat_create')).length,2,'second question did not create its own topic');
  await input.fill('下一题草稿');
  await quick.evaluate(() => {const t=window.quickTest;t.catalog.revision++;Object.assign(t.catalog.assistants[1],{name:'写作助手 v2',revision:2});t.catalog.assistants[1].settings.models[0].model='chat-v2';t.emit('quick-ask-config-changed',{});});
  await text(quick,'设置已更新，当前回答结束后生效');assert.doesNotMatch(await quick.locator('header').textContent(),/写作助手 v2/);
  await quick.getByRole('button',{name:'停止回答',exact:true}).click();await ready();
  await text(quick,'写作助手 v2');assert.equal(await input.inputValue(),'下一题草稿');
  assert.equal((await commands(quick,'stardust_chat_cancel')).length,1);
  await input.fill('失败后保留');await quick.evaluate(() => { window.quickTest.failSend=true; });await send.click();await text(quick,'fixture send failed');assert.equal(await input.inputValue(),'失败后保留');
  await quick.evaluate(() => { window.quickTest.badAck=true; });await send.click();await text(quick,'响应标识不匹配');assert.equal(await input.inputValue(),'失败后保留');
  assert.equal((await commands(quick,'stardust_chat_create')).at(-1).assistant_revision,2);
  assert.equal((await commands(quick,'stardust_chat_send')).at(-1).models[0].model,'chat-v2');
  await quick.evaluate(() => { const t=window.quickTest;for(const record of t.records.values())for(const exchange of record.exchanges)for(const response of exchange.responses)response.status='completed';window.dispatchEvent(new Event('focus')); });
  await quick.getByRole('button',{name:'重新读取设置',exact:true}).click();
  await input.fill('交给工作台的问题');await send.click();await quick.waitForFunction(() => document.querySelector('[aria-label="快速提问内容"]').value==='');
  await quick.evaluate(() => window.quickTest.advance('completed','工作台可继续此话题'));await ready();
  await quick.evaluate(() => { window.quickTest.failHandoff=true; });await quick.getByRole('button',{name:'在工作台打开',exact:true}).click();await text(quick,'fixture platform unavailable');
  await quick.getByRole('button',{name:'在工作台打开',exact:true}).click();await text(quick,'已请求在工作台打开此话题');
  assert.equal((await commands(quick,'stardust_assistants_save')).length,0);assert.equal((await commands(quick,'save_stardust_config')).length,0);assert.equal((await commands(quick,'stardust_chat_draft')).length,0);
  assert.equal(await quick.evaluate(() => window.quickTest.catalog.selectedId),'default','Quick Ask changed shared selection');
  const layout = await quick.locator('[data-stardust-quick-ask]').evaluate(node => ({height:node.getBoundingClientRect().height,scroll:document.documentElement.scrollHeight,viewport:innerHeight,composer:document.querySelector('[aria-label="快速提问内容"]').getBoundingClientRect().bottom}));
  assert.ok(layout.height<=layout.viewport+1&&layout.scroll<=layout.viewport+1&&layout.composer<=layout.viewport,'Quick Ask overflowed its managed window');

  // A separate WebView consumes a durable mailbox replay; no JS module state is shared.
  const seed = await quick.evaluate(() => ({snapshot:window.quickTest.snapshot(),pending:window.quickTest.pending,flags:{holdRead:true}}));
  const platform = await browser.newPage({ viewport:{width:1280,height:900} });platform.on('pageerror',error=>errors.push(String(error)));
  await platform.addInitScript(value => { window.quickSeed=value; },seed);await platform.goto(origin+'?mode=platform');
  await platform.waitForFunction(() => window.quickTest.held.length===1);
  assert.equal(await platform.evaluate(() => window.quickTest.acks.length),0,'ACK preceded topic adoption');
  await platform.evaluate(() => window.quickTest.held.shift()());
  await platform.waitForFunction(() => window.quickTest.acks.includes(window.quickSeed.pending.requestId));
  assert.equal(await platform.locator('[data-stardust-workspace]').getAttribute('data-stardust-workspace'),'chat');
  await text(platform,'工作台可继续此话题');assert.equal(await platform.evaluate(() => window.quickTest.catalog.selectedId),'writer');
  const knownId=seed.pending.topicId;
  await platform.evaluate(id => {const t=window.quickTest;const copy=structuredClone(t.records.get(id));copy.id='new.not.in.list';copy.title='New direct handoff';t.records.set(copy.id,copy);t.holdRead=true;t.request('new.request',copy.id);},knownId);
  await platform.waitForFunction(() => window.quickTest.held.length===1);assert.equal(await platform.evaluate(() => window.quickTest.acks.includes('new.request')),false);
  await platform.evaluate(() => window.quickTest.held.shift()());await platform.waitForFunction(() => window.quickTest.acks.includes('new.request'));
  await platform.evaluate(id => {const t=window.quickTest;t.failRead=true;t.request('retry.request',id);},knownId);
  await platform.getByRole('button',{name:'重试打开话题',exact:true}).waitFor();assert.equal(await platform.evaluate(() => window.quickTest.acks.includes('retry.request')),false);
  await platform.getByRole('button',{name:'重试打开话题',exact:true}).click();await platform.waitForFunction(() => window.quickTest.acks.includes('retry.request'));

  // Hold an earlier ACK while the new receipt arrives. Its completion cannot clear or retarget the newer one.
  await platform.evaluate(() => {const t=window.quickTest;t.holdAck=true;t.request('old.ack','new.not.in.list');});
  await platform.waitForFunction(() => window.quickTest.held.length===1);
  await platform.evaluate(id => window.quickTest.request('latest.request',id),knownId);
  await platform.waitForFunction(() => window.quickTest.acks.includes('latest.request'));
  await platform.evaluate(() => window.quickTest.held.shift()());
  assert.equal(await platform.evaluate(() => window.quickTest.pending),null);
  const ackCount=await platform.evaluate(() => window.quickTest.acks.length);
  await platform.evaluate(() => window.quickTest.emit('stardust-chat-handoff',{requestId:'old.ack',purpose:'chat',assistantId:'writer',topicId:'new.not.in.list'}));
  await platform.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  assert.equal(await platform.evaluate(() => window.quickTest.acks.length),ackCount,'completed late replay reopened an older receipt');

  await platform.evaluate(() => {const t=window.quickTest;t.failAck=true;t.request('ack.retry','new.not.in.list');});
  await text(platform,'fixture ACK failed');await platform.getByRole('button',{name:'重试打开话题',exact:true}).click();await platform.waitForFunction(() => window.quickTest.acks.includes('ack.retry'));
  // Remount with an unacknowledged request; listener-first READY replays it after the view returns.
  await platform.evaluate(() => {const t=window.quickTest;t.show(false);});
  await platform.waitForFunction(() => window.quickTest.listenerCount('stardust-chat-handoff')===0);
  await platform.evaluate(id => {const t=window.quickTest;t.pending={requestId:'remount.request',purpose:'chat',assistantId:'writer',topicId:id};t.show(true);},knownId);
  await platform.waitForFunction(() => window.quickTest.acks.includes('remount.request'));

  // Ordinary settings CAS holds the frame busy. Keep the latest receipt until it is safe to navigate.
  await platform.evaluate(() => {window.quickTest.config.stardust.workbench.futureMetadata={owner:'preserve me'};});
  await platform.locator('[data-stardust-navigation="settings"]').click();
  const shortcut=platform.getByRole('textbox',{name:'快速提问快捷键',exact:true});await shortcut.waitFor();
  const save=platform.getByRole('button',{name:'保存全部默认设置',exact:true});
  await shortcut.fill(' Ctrl+Shift+Space');assert.equal(await save.isDisabled(),true,'noncanonical shortcut passed config validation');
  await shortcut.fill('Ctrl+Alt+Space');
  await platform.getByRole('combobox',{name:'快速提问助手',exact:true}).click();
  await platform.getByRole('option',{name:'默认助手',exact:true}).click();
  assert.equal(await platform.evaluate(()=>window.quickTest.catalog.selectedId),'writer','editing Quick Ask changed the shared assistant');
  await platform.evaluate(()=>{window.quickTest.holdConfig=true;});await save.click();await platform.waitForFunction(()=>window.quickTest.held.length===1);
  await platform.evaluate(id=>window.quickTest.request('busy.old',id),knownId);
  await platform.evaluate(()=>window.quickTest.request('busy.latest','new.not.in.list'));
  await text(platform,'当前操作结束后将打开快速提问的话题');
  assert.equal(await platform.locator('[data-stardust-workspace]').getAttribute('data-stardust-workspace'),'settings');
  assert.equal(await platform.evaluate(()=>window.quickTest.acks.includes('busy.latest')),false);
  await platform.evaluate(()=>window.quickTest.held.shift()());await platform.waitForFunction(()=>window.quickTest.acks.includes('busy.latest'));
  assert.equal(await platform.evaluate(()=>window.quickTest.acks.includes('busy.old')),false,'queued receipt was not coalesced to latest');
  assert.deepEqual(await platform.evaluate(()=>window.quickTest.config.stardust.workbench.quickAsk),{shortcut:'Ctrl+Alt+Space',assistantId:'default'});
  assert.deepEqual(await platform.evaluate(()=>window.quickTest.config.stardust.workbench.futureMetadata),{owner:'preserve me'});
  assert.equal(await platform.evaluate(()=>window.quickTest.catalog.selectedId),'writer');

  await platform.evaluate(id=>{const t=window.quickTest;const record=structuredClone(t.records.get(id));record.id='default.topic';record.assistantId='default';t.records.set(record.id,record);t.failSelect=true;t.request('select.retry',record.id,'default');},knownId);
  await text(platform,'切换话题助手失败');assert.equal(await platform.evaluate(()=>window.quickTest.acks.includes('select.retry')),false);
  await platform.getByRole('button',{name:'重试打开话题',exact:true}).click();await platform.waitForFunction(()=>window.quickTest.acks.includes('select.retry'));
  assert.deepEqual(errors,[]);
  console.log('Quick Ask passed: real native ACL scoped only to platform/quick_ask with exactly the three exercised window-control permissions, actual App routes in two WebViews, readonly assistant projection, one persisted topic per question, exact input and model snapshot, IME/repeat/duplicate guards, early streaming/tool approval across stale reads, stop/Esc/hide retention, deferred settings, send/ACK failures, bounded layout, native listener-before-ready, direct new-topic adoption before ACK, read/select retries, stale ACK/replay fences, remount recovery, settings CAS/validation and latest handoff retained while the frame is busy.');
} catch (error) {
  console.error(JSON.stringify({error:String(error),pageErrors:errors,pages:await Promise.all((browser?.contexts()??[]).flatMap(context=>context.pages()).map(page=>page.evaluate(()=>({url:location.href,text:document.body.textContent?.slice(-3500),commands:window.quickTest?.commands.slice(-8)})).catch(()=>null)))},null,2));
  throw error;
} finally {
  await browser?.close();if(server)await new Promise(done=>server.close(done));
  rmSync(fixture,{recursive:true,force:true,maxRetries:5,retryDelay:100});
}
