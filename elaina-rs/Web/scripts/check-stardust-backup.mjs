import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import { launchTestBrowser } from './lib/playwright-browser.mjs';

// Render the real global settings, backup hook and protocol client. Only the
// native transport is replaced; browser interactions exercise actual controls.
const web = join(dirname(fileURLToPath(import.meta.url)), '..');
const source = name => JSON.stringify(join(web, 'src', name).replaceAll('\\', '/'));
const fixture = mkdtempSync(join(tmpdir(), 'elaina-backup-settings-'));
let browser;
try {
  await build({ stdin: { resolveDir: web, loader: 'tsx', contents: `
    import React,{useState}from'react';import{createRoot}from'react-dom/client';
    import StardustGlobalSettings from ${source('UI/StardustGlobalSettings.tsx')};
    import {DEFAULT_STARDUST_CHAT_DISPLAY} from ${source('Service/stardustWorkspaceTypes.ts')};
    const copy=value=>structuredClone(value),check=(value,message)=>{if(!value)throw Error(message)};
    const original={providers:{},companion:{session_id:'untouched'},stardust:{
      modelPrimary:{provider:'',model:''},modelBackup:null,persona:'chapter',voiceEnabled:false,
      director:{pace:'natural',initiative:'natural',narration:'light',perspective:'third_person',allowUserActions:false},
      maxBeats:4,speechLookahead:2,worldBookMaxEntries:6,worldBookMaxChars:1800,styleExampleMax:2,cardImportEnabled:true,
      promptPresets:{enabled:false,selectedPresetId:'',presets:[],preferCharacterPrompts:false},
      futureWorkspace:{retained:'must survive'}}};
    const t=window.backupTest={saved:copy(original),writes:[],creates:[],picks:[],busy:[],configReads:0,
      holdSave:false,holdBackup:false,holdDirectory:false,failBackup:false,failRead:false,conflict:false,
      status:{running:false,lastSuccess:null,lastAttempt:null,error:null,retentionWarning:null,nextDue:null},
      chosen:{status:'cancelled'},report:{path:'C:/Backups/workbench-fixture.zip',createdAt:'2026-10-08T14:00:00Z',appVersion:'0.8.0',tables:18,rows:123,blobs:4,blobBytes:1000,archiveBytes:10240}};
    const ok=payload=>({ok:true,payload}),fail=message=>({ok:false,error:{message}});
    const callbacks=new Map(),listeners=new Map();let callbackId=0;
    window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:(_event,id)=>listeners.delete(id)};
    window.__TAURI_INTERNALS__={transformCallback:fn=>{callbacks.set(++callbackId,fn);return callbackId;},unregisterCallback:id=>callbacks.delete(id),invoke:async(name,args)=>{
      if(name==='plugin:event|listen'){listeners.set(++callbackId,args);return callbackId;}
      if(name==='plugin:event|unlisten'){listeners.delete(args.eventId);return;}
      check(name==='dispatch_app_command','Unexpected native call '+name);
      const c=args.command,p=c.payload;check(c.target==='runtime.elaina'&&c.source==='ui.frontend','Wrong command route');
      if(p.scope==='runtime_config'){t.configReads++;return ok(copy(t.saved));}
      if(p.scope==='model_catalog')return ok({version:1,providers:{}});
      if(p.scope==='stardust_mcp_servers')return ok([]);
      if(p.scope==='stardust_assistants'){
        check(c.kind==='settings_read','Assistant picker must only read the catalog');
        return ok({revision:1,selectedId:'default',assistants:[{id:'default',name:'Default',revision:1,settings:{models:[],systemPrompt:'',maxContextMessages:40},display:DEFAULT_STARDUST_CHAT_DISPLAY,outputDirectory:null}]});
      }
      if(p.scope==='global_shortcuts')return ok({shortcuts:[{id:'companion',requested:'Ctrl+Space',active:'Ctrl+Space',state:'supported',registration:'registered',message:''}]});
      if(p.scope==='stardust_backup_status'){
        check(c.kind==='settings_read','Status must be read-only');
        if(t.failRead)return fail('fixture status unavailable');
        return ok(copy(t.status));
      }
      check(c.kind==='settings_write','Wrong write kind');
      if(p.action==='save_stardust_config'){
        t.writes.push(copy(p));if(t.holdSave)await new Promise(resolve=>t.releaseSave=resolve);
        if(t.conflict)return fail('fixture config conflict');
        check(JSON.stringify(p.expected_stardust)===JSON.stringify(t.saved.stardust),'Expected CAS snapshot must be exact');
        t.saved.stardust=copy(p.stardust);return ok({success:true});
      }
      if(p.action==='stardust_choose_output_directory'){
        t.picks.push(copy(p));if(t.holdDirectory)await new Promise(resolve=>t.releaseDirectory=resolve);
        return ok(copy(t.chosen));
      }
      if(p.action==='stardust_backup_create'){
        t.creates.push(copy(p));t.status.running=true;
        if(t.holdBackup)await new Promise(resolve=>t.releaseBackup=resolve);
        t.status.running=false;t.status.lastAttempt=t.report.createdAt;
        if(t.failBackup){t.status.error='fixture disk full';return fail(t.status.error);}
        t.status.error=null;t.status.lastSuccess=copy(t.report);return ok(copy(t.report));
      }
      throw Error('Unexpected protocol '+JSON.stringify(p));
    }};
    function Fixture(){const[key,setKey]=useState(0),[busy,setBusy]=useState(false);t.remount=()=>setKey(k=>k+1);
      return <><output id="global-busy">{String(busy)}</output><StardustGlobalSettings key={key} onBusyChange={value=>{t.busy.push(value);setBusy(value);}}/></>;}
    createRoot(document.getElementById('root')).render(<React.StrictMode><Fixture/></React.StrictMode>);
  ` }, bundle: true, format: 'iife', jsx: 'automatic', tsconfigRaw: {}, outfile: join(fixture, 'app.js'), define: { 'process.env.NODE_ENV': '"development"' } });
  browser = await launchTestBrowser();
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', error => errors.push(String(error)));
  await page.route('http://backup.test/**', route => route.fulfill({ contentType: 'text/html', body: '<div id="root"></div>' }));
  await page.goto('http://backup.test/');
  await page.addScriptTag({ content: readFileSync(join(fixture, 'app.js'), 'utf8') });
  const backup = page.locator('[data-stardust-backup-settings]');
  const directory = page.getByRole('textbox', { name: '备份目录', exact: true });
  const keep = page.getByRole('spinbutton', { name: '保留备份数量', exact: true });
  const schedule = page.getByRole('combobox', { name: '定时备份', exact: true });
  const save = page.getByRole('button', { name: '保存全部默认设置', exact: true });
  const create = () => page.getByRole('button', { name: /^(立即备份|正在备份…)$/ });
  const refresh = async () => {
    await page.getByRole('button', { name: '刷新备份状态', exact: true }).click();
    await page.waitForFunction(() => !Array.from(document.querySelectorAll('button')).find(button => button.textContent === '刷新备份状态')?.disabled);
  };
  const waitBusy = busy => page.waitForFunction(value => document.querySelector('#global-busy')?.textContent === String(value), busy);
  const chooseSchedule = async name => { await schedule.click(); await page.getByRole('option', { name, exact: true }).click(); };
  await backup.waitFor();
  await refresh();
  assert.equal(await schedule.getAttribute('data-value'), 'off');
  assert.equal(await directory.inputValue(), '');
  assert.equal(await keep.inputValue(), '7');
  assert.equal(await create().isDisabled(), true);
  assert.equal(await save.isDisabled(), false);
  assert.match(await backup.textContent(), /尚无成功记录/);

  await chooseSchedule('每天');
  assert.equal(await save.isDisabled(), true, 'Enabled schedule must require a directory');
  assert.match(await backup.textContent(), /请选择备份目录/);
  await page.getByRole('button', { name: '选择备份目录', exact: true }).click();
  await waitBusy(false);
  assert.equal(await directory.inputValue(), '', 'Cancelled picker changed the draft');
  await page.evaluate(() => { window.backupTest.holdDirectory = true; window.backupTest.chosen = { status: 'selected', path: 'C:/Backup folder ' }; });
  await page.getByRole('button', { name: '选择备份目录', exact: true }).click();
  await waitBusy(true);
  assert.equal(await save.isDisabled(), true);
  assert.equal(await create().isDisabled(), true);
  await refresh();
  await waitBusy(true); // A status read reporting idle must not release the picker lock.
  await page.evaluate(() => { window.backupTest.holdDirectory = false; window.backupTest.releaseDirectory(); });
  await waitBusy(false);
  assert.equal(await directory.inputValue(), 'C:/Backup folder ', 'Chosen path was trimmed');
  for (const invalid of ['0', '101', '1.5', '']) {
    await keep.fill(invalid);assert.equal(await save.isDisabled(), true, 'Invalid retention was accepted: ' + invalid);
  }
  await keep.fill('3');
  await page.evaluate(() => { window.backupTest.holdSave = true; });
  await save.click();
  await waitBusy(true);
  assert.equal(await create().isDisabled(), true, 'Backup overlapped a config save');
  assert.equal(await directory.isDisabled(), true);
  await page.evaluate(() => { window.backupTest.status.running = true; });
  await refresh();
  await page.evaluate(() => { window.backupTest.holdSave = false; window.backupTest.releaseSave(); });
  await page.waitForFunction(() => document.querySelector('[data-stardust-global-settings] [role="status"]')?.textContent?.includes('默认设置已保存'));
  await waitBusy(true); // The other section must keep the parent busy after save settles.
  assert.equal(await save.isDisabled(), true);
  await page.evaluate(() => { window.backupTest.status.running = false; window.backupTest.status.nextDue = '2026-10-09T14:00:00Z'; });
  // Running status is polled, so no extra click is required to unlock.
  await waitBusy(false);
  const saved = await page.evaluate(() => window.backupTest.saved);
  assert.deepEqual(saved.stardust.workbench.backup, { schedule: 'daily', directory: 'C:/Backup folder ', keep: 3 });
  assert.deepEqual(saved.stardust.futureWorkspace, { retained: 'must survive' });
  assert.deepEqual(saved.companion, { session_id: 'untouched' });
  const firstWrite = await page.evaluate(() => window.backupTest.writes[0]);
  assert.equal(firstWrite.expected_stardust.workbench, undefined, 'CAS snapshot was normalized before comparison');

  await directory.fill('C:/Manual backup ');
  await page.evaluate(() => { window.backupTest.holdBackup = true; });
  await create().evaluate(button => { button.click(); button.click(); });
  await waitBusy(true);
  assert.equal(await page.evaluate(() => window.backupTest.creates.length), 1, 'Rapid clicks created duplicate backups');
  assert.equal(await save.isDisabled(), true);
  assert.equal(await schedule.isDisabled(), true);
  await refresh();await waitBusy(true);
  await page.evaluate(() => { window.backupTest.holdBackup = false; window.backupTest.releaseBackup(); });
  await waitBusy(false);
  assert.equal(await page.evaluate(() => window.backupTest.creates[0].directory), 'C:/Manual backup ', 'Manual backup path was trimmed');
  assert.equal(await page.evaluate(() => window.backupTest.saved.stardust.workbench.backup.directory), 'C:/Backup folder ', 'Manual backup silently saved the draft');
  assert.match(await backup.textContent(), /workbench-fixture\.zip/);
  assert.match(await backup.textContent(), /123 条记录/);
  assert.match(await backup.textContent(), /4 个附件/);

  await page.evaluate(() => { window.backupTest.failBackup = true; });
  await create().click();
  await waitBusy(false);
  assert.match(await backup.textContent(), /fixture disk full/);
  assert.match(await backup.textContent(), /workbench-fixture\.zip/, 'Failed backup lost the previous successful report');
  await page.evaluate(() => { window.backupTest.failBackup = false; });
  await create().click();await waitBusy(false);
  assert.doesNotMatch(await backup.textContent(), /fixture disk full/, 'Retry retained the old failure');
  await page.evaluate(() => { window.backupTest.status.retentionWarning = 'fixture old archive locked'; });
  await refresh();
  assert.match(await backup.textContent(), /备份已保存，旧备份清理遇到问题：fixture old archive locked/);
  await page.evaluate(() => { window.backupTest.failRead = true; });
  await refresh();
  assert.match(await backup.textContent(), /fixture status unavailable/);
  assert.match(await backup.textContent(), /workbench-fixture\.zip/);
  await page.evaluate(() => { window.backupTest.failRead = false; });
  await refresh();
  assert.doesNotMatch(await backup.textContent(), /fixture status unavailable/);

  await chooseSchedule('每周');
  await page.evaluate(() => { window.backupTest.conflict = true; });
  await save.click();await waitBusy(false);
  assert.match(await page.locator('[data-stardust-global-settings] > div > [role="status"]').textContent(), /fixture config conflict/);
  assert.equal(await schedule.getAttribute('data-value'), 'weekly', 'CAS conflict discarded the draft');
  assert.equal(await directory.inputValue(), 'C:/Manual backup ');
  assert.equal(await page.evaluate(() => window.backupTest.saved.stardust.workbench.backup.schedule), 'daily');
  await page.evaluate(() => { window.backupTest.conflict = false; });
  await save.click();await waitBusy(false);
  assert.equal(await page.evaluate(() => window.backupTest.saved.stardust.workbench.backup.schedule), 'weekly');

  await page.getByText('如何从备份恢复', { exact: true }).click();
  const archive = "C:/Backup folder/it's $(whoami); archive.zip ";
  await page.getByRole('textbox', { name: '待恢复的备份文件', exact: true }).fill(archive);
  assert.equal(await page.getByLabel('PowerShell 离线恢复命令').textContent(), "& '.\\elaina-tauri-debug.exe' --restore-workbench 'C:/Backup folder/it''s $(whoami); archive.zip ' --confirm-restore");
  assert.equal(await page.getByLabel('POSIX 离线恢复命令').textContent(), "'./elaina-tauri' --restore-workbench 'C:/Backup folder/it'\\''s $(whoami); archive.zip ' --confirm-restore");
  assert.match(await backup.textContent(), /先关闭 Elaina/);
  assert.match(await backup.textContent(), /空数据库/);
  assert.match(await backup.textContent(), /相同版本/);
  assert.match(await backup.textContent(), /工具授权不会恢复/);
  assert.equal(await page.getByRole('button', { name: /恢复/ }).count(), 0, 'UI offered a restore action that cannot succeed in a seeded database');
  const reads = await page.evaluate(() => window.backupTest.configReads);
  await directory.fill('C:/unsaved');
  assert.equal(await page.evaluate(() => window.backupTest.configReads), reads, 'Parent busy callback identity restarted the settings effect');
  await page.evaluate(() => window.backupTest.remount());
  await page.waitForFunction(() => document.querySelector('[aria-label="备份目录"]')?.value === 'C:/Manual backup ');
  assert.equal(await schedule.getAttribute('data-value'), 'weekly');
  assert.equal(await keep.inputValue(), '3');
  assert.deepEqual(errors, []);
  console.log('Stardust backup settings passed: backward defaults, schedule/retention validation, picker cancellation and exact paths, CAS preservation/conflict/retry, duplicate prevention, cross-section busy aggregation, status polling/error/retention warning, success preservation, manual backup without config writes, correctly quoted offline guidance, remount persistence.');
} finally {
  await browser?.close();
  rmSync(fixture, { recursive: true, force: true });
}
