import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { mkdtempSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
const { chromium } = createRequire(import.meta.url)('playwright');
const web = join(dirname(fileURLToPath(import.meta.url)), '..');
const source = file => JSON.stringify(join(web, 'src', file).replaceAll('\\', '/'));
const fixture = mkdtempSync(join(tmpdir(), 'elaina-handbook-ui-'));
const evidence = process.env.ELAINA_HANDBOOK_EVIDENCE;
let browser;
try {
  await build({stdin:{resolveDir:web,loader:'tsx',contents:`
    import React,{useState} from 'react';
    import {createRoot} from 'react-dom/client';
    import LumosHandbook from ${source('UI/LumosHandbook.tsx')};
    import {useToolbarRenderSync} from ${source('Renderer/useToolbarRenderSync.ts')};
    const now='2026-09-26T08:20:00Z';
    const entry=(id,kind,title,body,links=[])=>({id,kind,title,body,links,group:'shared',quantity:1,source_ref:null,locked:false,archived:false,created_at:now,updated_at:now});
    const f=window.fixture={regions:[],callbacks:new Map(),listeners:new Map(),next:0,requests:[],readError:false,
      snapshot:{document:{version:1,character_id:'elaina',revision:1,history:[],drawings:[],entries:[
        entry('bookmark','item','银色书签','夹在旅途中的那本书里。细长的银色书签，末端是一颗小小的星。',['rain']),
        entry('rain','memory','雨停之前','窗外的雨还没停，我们读完了同一页。那枚书签，从此多了一段共同的记忆。',['bookmark'])]},
        total_changes:0,sources:[{id:'fact:tea',title:'偏好的茶',body:'旅行时喜欢喝温热的红茶。',group:'user',label:'Memora · 用户事实',at:now}],source_error:null,
        life:{energy:{level:.8,label:'精神充沛'},emotion:{mood:'平静'},needs:{hint:'想翻开书，看看接下来的故事。'},time:{phase_description:'午后的光'},last_tick_at:now},image_model:'Fixture / image-model'}};
    f.emit=()=>{for(const [id,{event}] of f.listeners) if(event==='object-event') f.callbacks.get(id)({payload:{source:'runtime.elaina',payload:{event:'handbook_changed'}}});};
    window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:(_event,id)=>f.listeners.delete(id)};
    window.__TAURI_INTERNALS__={convertFileSrc:()=> 'data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="640" height="360"><rect width="640" height="360" fill="#9b90a8"/><text x="180" y="185" fill="white" font-size="24">Illustration fixture</text></svg>'),
      transformCallback:callback=>{const id=++f.next;f.callbacks.set(id,callback);return id;},
      invoke:async(name,args)=>{
        if(name==='plugin:event|listen'){f.listeners.set(args.handler,args);return args.handler;}
        if(name==='plugin:event|unlisten'){f.listeners.delete(args.eventId);return;}
        if(name!=='dispatch_app_command') throw Error(name);
        const p=args.command.payload,doc=f.snapshot.document;
        if(p.hit_regions){f.regions=p.hit_regions;return {ok:true,payload:null};}
        if(p.scope==='lumos_handbook'){if(f.readError)throw Error('fixture unavailable');return {ok:true,payload:structuredClone(f.snapshot)};}
        f.requests.push(p);
        if(p.action==='save_handbook_entry'){
          if(p.revision!==doc.revision)return {ok:false,error:{message:'手记已发生变化，请刷新后再保存'}};
          const id=p.entry.id||'new-'+doc.revision,old=doc.entries.find(e=>e.id===id);
          if(old?.locked)return {ok:false,error:{message:'请先解锁'}};
          const saved={...entry(id,p.entry.kind,p.entry.title,p.entry.body),...p.entry,id};
          for(const e of doc.entries){e.links=e.links.filter(link=>link!==id);if(saved.links.includes(e.id))e.links.push(id);}
          doc.entries=doc.entries.filter(e=>e.id!==id);doc.entries.push(saved);
          doc.history.unshift({at:now,actor:'ui.frontend',action:'save',entry_id:id,before:old??null,after:saved});doc.revision++;
        } else if(p.action==='flag_handbook_entry'){doc.entries.find(e=>e.id===p.entry_id)[p.flag]=p.value;doc.revision++;}
        else if(p.action==='illustrate_handbook'){
          const job={...p,status:'running',created_at:now,updated_at:now,model:f.snapshot.image_model,drawing:null,error:null};
          doc.drawings.push(job);doc.revision++;return {ok:true,payload:structuredClone(job)};
        } else throw Error('unexpected command '+JSON.stringify(p));
        f.snapshot.total_changes=doc.history.length;return {ok:true,payload:structuredClone(f.snapshot)};
      }};
    function Fixture(){const [open,setOpen]=useState(true);useToolbarRenderSync(false);return <><button id="reopen" onClick={()=>setOpen(true)}>重新打开手记</button><LumosHandbook open={open} onClose={()=>setOpen(false)} anchor={{left:850,right:1180,top:240}}/></>;}
    createRoot(document.getElementById('root')).render(<React.StrictMode><Fixture/></React.StrictMode>);
  `},bundle:true,format:'iife',jsx:'automatic',tsconfigRaw:{},outfile:join(fixture,'app.js'),define:{'process.env.NODE_ENV':'"development"'}});
  browser=await chromium.launch({headless:true,...(process.env.ELAINA_TEST_BROWSER?{executablePath:process.env.ELAINA_TEST_BROWSER}:process.platform==='win32'?{channel:'msedge'}:{})});
  const page=await browser.newPage({viewport:{width:1280,height:920}});
  const errors=[];page.on('pageerror',e=>errors.push(String(e)));
  await page.route('http://elaina.test/**',route=>route.fulfill({contentType:'text/html',body:'<html><head><meta charset="utf-8"></head><body style="margin:0;background:#d8d5dd"><div id="root"></div></body></html>'}));
  await page.goto('http://elaina.test/');
  await page.addStyleTag({content:readFileSync(join(fixture,'app.css'),'utf8')});
  await page.addScriptTag({content:readFileSync(join(fixture,'app.js'),'utf8')});
  const panel=page.getByRole('dialog',{name:'Lumos 旅途手记'});
  await panel.getByText('精神充沛',{exact:true}).waitFor();
  await page.waitForFunction(()=>window.fixture.listeners.size===1);
  const sideBounds=await panel.boundingBox();assert.ok(sideBounds.x>=16&&sideBounds.x+sideBounds.width<=850&&sideBounds.y+sideBounds.height<=920);
  const click=async(locator)=>{
    await locator.scrollIntoViewIfNeeded();const box=await locator.boundingBox();assert.ok(box);
    await page.waitForFunction(({x,y})=>window.fixture.regions.some(r=>r.behavior==='interactive'&&x>=r.bounds.x&&x<=r.bounds.x+r.bounds.width&&y>=r.bounds.y&&y<=r.bounds.y+r.bounds.height),{x:box.x+box.width/2,y:box.y+box.height/2});
    await locator.click();
  };
  if(evidence){mkdirSync(evidence,{recursive:true});await panel.screenshot({path:resolve(evidence,'lumos-handbook-side.png')});}
  await click(panel.getByRole('button',{name:'展开手记'}));
  await click(panel.getByRole('navigation').getByRole('button',{name:'行囊',exact:true}));
  await click(panel.locator('.lh-list button').first());
  await click(panel.locator('.lh-links').getByRole('button',{name:/雨停之前/}));
  await panel.locator('.lh-detail h2').filter({hasText:'雨停之前'}).waitFor();
  await click(panel.locator('.lh-links').getByRole('button',{name:/银色书签/}));
  await panel.locator('.lh-detail h2').filter({hasText:'银色书签'}).waitFor();
  if(evidence)await panel.screenshot({path:resolve(evidence,'lumos-handbook-wide.png')});
  await click(panel.getByRole('button',{name:'锁定',exact:true}));assert.equal(await panel.getByRole('button',{name:'编辑',exact:true}).isDisabled(),true);
  await click(panel.getByRole('button',{name:'解锁',exact:true}));
  await click(panel.getByRole('button',{name:'编辑',exact:true}));await panel.getByLabel('数量',{exact:true}).fill('2');
  await click(panel.getByRole('button',{name:'保存条目',exact:true}));
  assert.equal(await page.evaluate(()=>window.fixture.snapshot.document.entries.find(e=>e.id==='bookmark').quantity),2);
  await click(panel.getByRole('button',{name:'准备配图',exact:true}));
  await panel.getByLabel('发给生图模型的描述').fill('one explicit bookmark illustration');
  await click(panel.getByRole('button',{name:'生成并保存',exact:true}));
  await panel.getByText('正在绘制，可以继续翻阅…',{exact:true}).waitFor();
  await page.keyboard.press('Escape');await panel.waitFor({state:'detached'});await page.waitForFunction(()=>window.fixture.listeners.size===0&&window.fixture.regions.length===0);
  await page.evaluate(()=>{const job=window.fixture.snapshot.document.drawings[0];job.status='finished';job.drawing={id:'generated',image_path:'fixture.png',record_path:'fixture.md'};window.fixture.snapshot.document.revision++;});
  await page.locator('#reopen').click();await panel.getByRole('img',{name:'此条目的生成插图'}).waitFor();
  assert.equal(await page.evaluate(()=>window.fixture.requests.filter(r=>r.action==='illustrate_handbook').length),1);
  await click(panel.getByRole('navigation').getByRole('button',{name:'记忆',exact:true}));
  await click(panel.getByRole('button',{name:'整理进手记',exact:true}));
  await panel.getByLabel('标题',{exact:true}).fill('一杯红茶');
  await panel.getByRole('checkbox',{name:/银色书签/}).check();
  await click(panel.getByRole('button',{name:'保存条目',exact:true}));
  await panel.locator('.lh-detail h2').filter({hasText:'一杯红茶'}).waitFor();
  await click(panel.locator('.lh-links').getByRole('button',{name:/银色书签/}));
  assert.ok(await panel.locator('.lh-links').getByRole('button',{name:/一杯红茶/}).count());
  await click(panel.getByRole('navigation').getByRole('button',{name:'世界',exact:true}));
  await click(panel.getByRole('button',{name:'＋ 新条目',exact:true}));
  await panel.getByLabel('条目类型').selectOption('place');await panel.getByLabel('标题',{exact:true}).fill('街角的书店');
  await panel.getByLabel('内容',{exact:true}).fill('窗边留着一张小桌。');
  await click(panel.getByRole('button',{name:'保存条目',exact:true}));
  await panel.locator('.lh-detail h2').filter({hasText:'街角的书店'}).waitFor();
  await click(panel.getByRole('button',{name:'归档',exact:true}));await click(panel.getByRole('button',{name:'恢复',exact:true}));
  await page.setViewportSize({width:390,height:740});
  const bounds=await panel.boundingBox();assert.ok(bounds.x>=0&&bounds.x+bounds.width<=390&&bounds.y+bounds.height<=740);
  assert.equal(await panel.evaluate(el=>el.scrollWidth>el.clientWidth),false);
  if(evidence)await panel.screenshot({path:resolve(evidence,'lumos-handbook-narrow.png')});
  await page.evaluate(()=>{window.fixture.readError=true;});await click(panel.getByRole('button',{name:'刷新手记'}));
  await panel.getByRole('alert').filter({hasText:'fixture unavailable'}).waitFor();
  await page.evaluate(()=>{window.fixture.readError=false;});await click(panel.getByRole('button',{name:'刷新手记'}));
  await page.waitForFunction(()=>!document.querySelector('.lh-error'));
  assert.deepEqual(errors,[]);
  console.log('Lumos handbook UI passed: native hit regions, side/expanded/narrow layouts, bidirectional links, locks, quantity edit, manual illustration, close/reopen while running, memory provenance, place creation, archive/restore, read failure/recovery, listener cleanup. Provider and backend are fixture-controlled.');
} finally {await browser?.close();rmSync(fixture,{recursive:true,force:true});}
