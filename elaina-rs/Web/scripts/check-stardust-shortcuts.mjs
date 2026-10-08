import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import { launchTestBrowser } from './lib/playwright-browser.mjs';

const web = join(dirname(fileURLToPath(import.meta.url)), '..');
const source = name => JSON.stringify(join(web, 'src', name).replaceAll('\\', '/'));
const fixture = mkdtempSync(join(tmpdir(), 'elaina-shortcut-settings-'));
let browser;
try {
  await build({ stdin: { resolveDir: web, loader: 'tsx', contents: `
    import React,{useState}from'react';import{createRoot}from'react-dom/client';
    import StardustGlobalSettings from ${source('UI/StardustGlobalSettings.tsx')};
    import {normalizeStardustConfig} from ${source('Service/tts.ts')};
    import {DEFAULT_STARDUST_CHAT_DISPLAY} from ${source('Service/stardustWorkspaceTypes.ts')};
    const copy=value=>structuredClone(value),check=(value,message)=>{if(!value)throw Error(message)};
    const config={providers:{},stardust:normalizeStardustConfig({modelPrimary:{provider:'',model:''},modelBackup:null,
      persona:'',voiceEnabled:false,cardImportEnabled:true,director:{pace:'natural',initiative:'natural',narration:'light',perspective:'third_person',allowUserActions:false}})};
    const callbacks=new Map(),listeners=new Map();let callbackId=0;
    const t=window.shortcutTest={snapshot:{shortcuts:[{id:'companion',requested:'Ctrl+Space',active:'Ctrl+Space',state:'supported',registration:'registered',message:'系统快捷键已注册。'}]},
      reads:[],writes:[],holdNext:0,held:[],failRead:false,failListen:false};
    t.emit=payload=>{for(const[id,listener]of listeners)if(listener.event==='global-shortcuts-changed')callbacks.get(listener.handler)?.({event:listener.event,id,payload});};
    t.listenerCount=()=>Array.from(listeners.values()).filter(listener=>listener.event==='global-shortcuts-changed').length;
    window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:(_event,id)=>listeners.delete(id)};
    window.__TAURI_INTERNALS__={transformCallback:fn=>{callbacks.set(++callbackId,fn);return callbackId;},unregisterCallback:id=>callbacks.delete(id),invoke:async(name,args)=>{
      if(name==='plugin:event|listen'){if(t.failListen)throw Error('fixture event subscription failed');listeners.set(++callbackId,args);return callbackId;}
      if(name==='plugin:event|unlisten'){listeners.delete(args.eventId);return;}
      check(name==='dispatch_app_command','Unexpected native call '+name);
      const c=args.command,p=c.payload;check(c.target==='runtime.elaina'&&c.source==='ui.frontend','Wrong command route');
      const ok=payload=>({ok:true,payload});
      if(c.kind!=='settings_read'){t.writes.push(copy(c));throw Error('Shortcut settings must remain read-only');}
      if(p.scope==='runtime_config')return ok(copy(config));
      if(p.scope==='model_catalog')return ok({version:1,providers:{}});
      if(p.scope==='stardust_mcp_servers')return ok([]);
      if(p.scope==='stardust_assistants')return ok({revision:1,selectedId:'default',assistants:[{id:'default',name:'Default',revision:1,settings:{models:[],systemPrompt:'',maxContextMessages:40},display:DEFAULT_STARDUST_CHAT_DISPLAY,outputDirectory:null}]});
      if(p.scope==='stardust_backup_status')return ok({running:false,lastSuccess:null,lastAttempt:null,error:null,retentionWarning:null,nextDue:null});
      check(p.scope==='global_shortcuts','Unexpected settings scope '+p.scope);
      t.reads.push(copy(c));
      if(t.failRead)return {ok:false,error:{message:'fixture shortcut status unavailable'}};
      const response=ok(copy(t.snapshot));
      if(t.holdNext>0){t.holdNext--;return await new Promise(resolve=>t.held.push(()=>resolve(response)));}
      return response;
    }};
    function Fixture(){const[shown,setShown]=useState(true),[busy,setBusy]=useState(false);t.show=setShown;
      return <><output id="global-busy">{String(busy)}</output>{shown&&<StardustGlobalSettings onBusyChange={setBusy}/>}</>;}
    createRoot(document.getElementById('root')).render(<React.StrictMode><Fixture/></React.StrictMode>);
  ` }, bundle: true, format: 'iife', jsx: 'automatic', tsconfigRaw: {}, outfile: join(fixture, 'app.js'), define: { 'process.env.NODE_ENV': '"development"' } });
  browser = await launchTestBrowser();
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', error => errors.push(String(error)));
  await page.route('http://shortcut-settings.test/**', route => route.fulfill({ contentType: 'text/html', body: '<div id="root"></div>' }));
  await page.goto('http://shortcut-settings.test/');
  await page.addScriptTag({ content: readFileSync(join(fixture, 'app.js'), 'utf8') });
  const section = page.locator('[data-stardust-shortcut-settings]');
  const companion = page.locator('[data-global-shortcut="companion"]');
  const save = page.getByRole('button', { name: '保存全部默认设置', exact: true });
  const refresh = async () => {
    await page.getByRole('button', { name: '刷新快捷键状态', exact: true }).click();
    await page.waitForFunction(() => !Array.from(document.querySelectorAll('button')).find(button => button.textContent === '刷新快捷键状态')?.disabled);
  };
  const waitText = text => page.waitForFunction(value => document.querySelector('[data-stardust-shortcut-settings]')?.textContent?.includes(value), text);
  const update = async patch => {
    await page.evaluate(patch => { Object.assign(window.shortcutTest.snapshot.shortcuts[0], patch); window.shortcutTest.emit({ ignored: 'read the authoritative snapshot' }); }, patch);
  };
  await companion.waitFor();
  await page.waitForFunction(() => window.shortcutTest.listenerCount() === 1);
  await waitText('已注册 · 可用');
  assert.match(await companion.textContent(), /Companion 陪伴窗口/);
  assert.deepEqual(await companion.locator('dd').allTextContents(), ['Ctrl+Space', 'Ctrl+Space']);
  assert.match(await section.textContent(), /回到陪伴窗口按 Ctrl\+Space/);
  assert.match(await section.textContent(), /系统托盘/);
  assert.equal(await section.getByRole('textbox').count(), 0, 'Native registration status must remain read-only');

  await update({ registration: 'conflict', state: 'degraded', active: null, message: 'Ctrl+Space 已被其他程序占用。' });
  await waitText('组合键冲突 · 功能受限');
  assert.match(await companion.textContent(), /Ctrl\+Space 已被其他程序占用/);
  assert.deepEqual(await companion.locator('dd').allTextContents(), ['Ctrl+Space', '未注册']);
  await update({ active: 'Ctrl+Shift+Space', message: '新组合键被占用，保留原快捷键。' });
  await waitText('新请求未生效');
  assert.deepEqual(await companion.locator('dd').allTextContents(), ['Ctrl+Space', 'Ctrl+Shift+Space']);

  await update({ requested: 'Not+A+Key', active: null, registration: 'invalid', state: 'degraded', message: '无法识别组合键 Not+A+Key。' });
  await waitText('组合键无效');
  assert.match(await companion.textContent(), /无法识别组合键 Not\+A\+Key/);
  await update({ requested: 'Ctrl+Space', registration: 'unsupported', state: 'unsupported', message: '当前桌面不支持系统快捷键。' });
  await waitText('平台不支持 · 不支持');
  await update({ registration: 'failed', state: 'unknown', message: '尚未得到系统注册结果。' });
  await waitText('注册失败 · 状态未知');
  assert.equal(await save.isDisabled(), false, 'Read-only shortcut failure locked unrelated settings');
  assert.equal(await page.locator('#global-busy').textContent(), 'false');

  await update({ active: 'Control+Space', registration: 'registered', state: 'supported', message: '系统使用规范写法。' });
  await waitText('系统报告的组合键写法不同');
  assert.doesNotMatch(await companion.textContent(), /新请求未生效/, 'A registered canonical spelling was reported as failed');
  await page.evaluate(() => { window.shortcutTest.snapshot = { shortcuts: [] }; window.shortcutTest.emit({}); });
  await waitText('暂时没有已报告的快捷键状态');
  assert.equal(await companion.count(), 0);

  await page.evaluate(() => { window.shortcutTest.snapshot = {}; window.shortcutTest.emit({}); });
  await waitText('快捷键状态格式无效');
  assert.match(await section.textContent(), /当前显示上次读取的结果/);
  assert.equal(await save.isDisabled(), false);
  await page.evaluate(() => {
    window.shortcutTest.snapshot = { shortcuts: [{ id: 'companion', requested: 'Ctrl+Space', active: 'Ctrl+Space', state: 'supported', registration: 'registered', message: '已重试成功。' }] };
  });
  await refresh();await waitText('已重试成功');
  assert.equal(await section.getByRole('alert').count(), 0);
  await page.evaluate(() => { window.shortcutTest.failRead = true; });
  await refresh();await waitText('fixture shortcut status unavailable');
  assert.match(await companion.textContent(), /已重试成功/);
  assert.equal(await save.isDisabled(), false);
  await page.evaluate(() => { window.shortcutTest.failRead = false; });
  await refresh();
  assert.equal(await section.getByRole('alert').count(), 0);

  // A stale response that completes after a changed event cannot replace it.
  await page.evaluate(() => {
    Object.assign(window.shortcutTest.snapshot.shortcuts[0], { registration: 'conflict', state: 'degraded', message: 'stale conflict' });
    window.shortcutTest.holdNext = 1;window.shortcutTest.emit({});
  });
  await page.waitForFunction(() => window.shortcutTest.held.length === 1);
  await update({ registration: 'registered', state: 'supported', message: '新的权威状态。' });
  await waitText('新的权威状态');
  await page.evaluate(async () => { window.shortcutTest.held.shift()(); await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))); });
  assert.match(await companion.textContent(), /新的权威状态/);
  assert.doesNotMatch(await companion.textContent(), /stale conflict/);

  await page.evaluate(() => { window.shortcutTest.failListen = true; });
  await refresh();await waitText('fixture event subscription failed');
  assert.equal(await save.isDisabled(), false);
  await page.evaluate(() => { window.shortcutTest.failListen = false; });
  await refresh();
  await page.waitForFunction(() => window.shortcutTest.listenerCount() === 1);
  assert.equal(await section.getByRole('alert').count(), 0);
  await update({ message: '自动更新已恢复。' });
  await waitText('自动更新已恢复');

  await page.evaluate(() => { window.shortcutTest.holdNext = 1; window.shortcutTest.emit({}); });
  await page.waitForFunction(() => window.shortcutTest.held.length === 1);
  assert.equal(await save.isDisabled(), false, 'An in-flight read locked the whole settings view');
  await page.evaluate(() => window.shortcutTest.show(false));
  await page.waitForFunction(() => window.shortcutTest.listenerCount() === 0);
  await page.evaluate(() => window.shortcutTest.held.shift()());
  await page.evaluate(() => { window.shortcutTest.snapshot = { shortcuts: [] }; window.shortcutTest.show(true); });
  await waitText('暂时没有已报告的快捷键状态');
  await page.waitForFunction(() => window.shortcutTest.listenerCount() === 1);
  assert.deepEqual(await page.evaluate(() => window.shortcutTest.writes), []);
  assert.deepEqual(errors, []);
  console.log('Stardust shortcut settings passed: actual global settings and protocol, registered/conflict/invalid/unsupported/unknown states, retained active chord, canonical spelling, specific reasons and fallback, empty/malformed/read-error retry, stale-response fencing, native changed events, listener recovery/cleanup, and reads without global busy or writes.');
} finally {
  await browser?.close();
  rmSync(fixture, { recursive: true, force: true });
}
