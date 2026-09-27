// Persistent offline-journey reminder: survives remounts (restarts) until the
// page is opened and closed; the page itself stays in the handbook archive.
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
const { chromium } = createRequire(import.meta.url)('playwright');
const web = join(dirname(fileURLToPath(import.meta.url)), '..');
const source = file => JSON.stringify(join(web, 'src', file).replaceAll('\\', '/'));
const fixture = mkdtempSync(join(tmpdir(), 'elaina-journey-reminder-'));
let browser;
try {
  await build({stdin:{resolveDir:web,loader:'tsx',contents:`
    import React,{useState} from 'react';
    import {createRoot} from 'react-dom/client';
    import OfflineJourneyCard from ${source('UI/OfflineJourneyCard.tsx')};
    import {useJourneyInbox} from ${source('Service/useJourneyInbox.ts')};
    import {onHandbookRequest,requestHandbook} from ${source('Service/lumosHandbook.ts')};
    const page=(id,label,premise)=>({id,scene:'evening_stop',scene_label:label,last_observed_at:'2026-09-25T23:00:00+00:00',resumed_at:id,
      premise,beats:['（示例）买了面包。'],lingering_thought:'（示例）明天去钟楼。',archived_at:id,read_at:null});
    const f=window.fixture={requests:[],handbook:[],journeys:[page('2026-09-25T08:00:00+00:00','清晨启程','（示例）较早的一页。'),page('2026-09-26T08:00:00+00:00','傍晚歇脚','（示例）河边小镇。')],callbacks:new Map(),listeners:new Map(),next:0};
    onHandbookRequest(r=>f.handbook.push(r));
    const inbox=()=>({character_id:'elaina',unread:f.journeys.filter(j=>!j.read_at).reverse(),total:f.journeys.length});
    window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:(_e,id)=>f.listeners.delete(id)};
    window.__TAURI_INTERNALS__={transformCallback:cb=>{const id=++f.next;f.callbacks.set(id,cb);return id;},invoke:async(name,args)=>{
      if(name==='plugin:event|listen'){f.listeners.set(args.handler,args);return args.handler;}
      if(name==='plugin:event|unlisten')return;
      const p=args.command.payload;if(p.hit_regions)return {ok:true,payload:null};f.requests.push(p);
      if(p.scope==='lumos_journey_inbox')return {ok:true,payload:inbox()};
      if(p.action==='mark_journey_read'){f.journeys.find(j=>j.id===p.journey_id).read_at='now';return {ok:true,payload:inbox()};}
      throw Error('unexpected '+JSON.stringify(p));}};
    function Stage(){const j=useJourneyInbox(true);return j.latest&&<OfflineJourneyCard key={j.latest.id} page={j.latest} unreadCount={j.unreadCount}
      mascotRect={{left:700,top:120,width:320,height:560}} viewport={{width:1100,height:760}} onAsk={async()=>true}
      onRead={id=>{void j.markRead(id);}} onOpenArchive={id=>requestHandbook({page:'journey',journeyId:id})}/>;}
    let root;window.mount=()=>{root?.unmount();root=createRoot(document.getElementById('root'));root.render(<Stage/>);};window.mount();
  `},bundle:true,format:'iife',jsx:'automatic',tsconfigRaw:{},outfile:join(fixture,'app.js'),define:{'process.env.NODE_ENV':'"development"'}});
  browser=await chromium.launch({headless:true,...(process.env.ELAINA_TEST_BROWSER?{executablePath:process.env.ELAINA_TEST_BROWSER}:process.platform==='win32'?{channel:'msedge'}:{})});
  const page=await browser.newPage({viewport:{width:1100,height:760}});
  const errors=[];page.on('pageerror',e=>errors.push(String(e)));
  await page.route('http://elaina.test/**',r=>r.fulfill({contentType:'text/html',body:'<html><head><meta charset="utf-8"></head><body><div id="root"></div></body></html>'}));
  await page.goto('http://elaina.test/');
  await page.addStyleTag({content:readFileSync(join(fixture,'app.css'),'utf8')});
  await page.addScriptTag({content:readFileSync(join(fixture,'app.js'),'utf8')});
  const reminder=page.locator('.journey-reminder');
  await reminder.filter({hasText:'傍晚歇脚'}).waitFor();
  assert.ok((await reminder.textContent()).includes('还有 1 页'),'unread count shown');
  // A restart before reading keeps the reminder.
  await page.evaluate(()=>window.mount());
  await reminder.filter({hasText:'傍晚歇脚'}).waitFor();
  await reminder.click();await page.getByText('（示例）河边小镇。',{exact:true}).waitFor();
  assert.equal(await page.evaluate(()=>window.fixture.requests.filter(r=>r.action==='mark_journey_read').length),0,'opening alone does not consume the page');
  await page.getByRole('button',{name:'收起旅途手记'}).click();
  await page.waitForFunction(()=>window.fixture.requests.some(r=>r.action==='mark_journey_read'&&r.journey_id==='2026-09-26T08:00:00+00:00'));
  await reminder.filter({hasText:'清晨启程'}).waitFor();
  await reminder.click();await page.getByRole('button',{name:'在手记中查看全部'}).click();
  assert.deepEqual(await page.evaluate(()=>window.fixture.handbook),[{page:'journey',journeyId:'2026-09-25T08:00:00+00:00'}]);
  await reminder.waitFor({state:'detached'});
  await page.evaluate(()=>window.mount());await page.waitForTimeout(300);
  assert.equal(await reminder.count(),0,'read pages do not return after restart');
  assert.deepEqual(errors,[]);
  console.log('Journey reminder passed: survives remount until read, open alone keeps it, close marks read, next unread page follows, archive link opens handbook chapter, read pages stay dismissed after restart.');
} finally {await browser?.close();rmSync(fixture,{recursive:true,force:true});}
