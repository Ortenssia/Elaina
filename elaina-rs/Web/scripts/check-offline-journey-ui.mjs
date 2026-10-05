import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import { launchTestBrowser } from './lib/playwright-browser.mjs';

// Real React DOM and command bus; only the receiving Tauri IPC endpoint is mocked.
// Headless only. Playwright can be supplied via NODE_PATH without changing app dependencies.
const web = join(dirname(fileURLToPath(import.meta.url)), '..');
const source = file => JSON.stringify(join(web, 'src', file).replaceAll('\\', '/'));
const fixture = mkdtempSync(join(tmpdir(), 'elaina-journey-ui-'));
let browser;
try {
  await build({
    stdin: { resolveDir: web, loader: 'tsx', contents: `
      import React, { useState, useEffect } from 'react';
      import { createRoot } from 'react-dom/client';
      import OfflineJourneyCard from ${source('UI/OfflineJourneyCard.tsx')};
      import { useToolbarRenderSync } from ${source('Renderer/useToolbarRenderSync.ts')};
      import InteractiveSurface from ${source('Renderer/InteractiveSurface.tsx')};
      import { HitRegionRegistry } from ${source('Renderer/HitRegionRegistry.ts')};
      const page = { id:'2026-09-26T00:00:00Z', scene:'travel', scene_label:'旅途', last_observed_at:'2026-09-25T00:00:00Z',
        resumed_at:'2026-09-26T00:00:00Z', premise:'路边的小镇', beats:['风吹歪了路牌，她用魔法扶正。','在面包店遇见了朋友。'],
        lingering_thought:'下次还会回来。', archived_at:'2026-09-26T00:00:00Z', read_at:null };
      window.testJourney = { regions:[],questions:[],reads:[],archives:[],outcome:'success',pending:null,registry:()=>HitRegionRegistry.getAll() };
      window.__TAURI_INTERNALS__ = { invoke:async(name,args)=>{
        if(name!=='dispatch_app_command') throw Error(name);
        window.testJourney.regions=args.command.payload.hit_regions;
        return {ok:true,payload:null};
      }};
      function Fixture() {
        const [visible,setVisible]=useState(true);
        const [surface,setSurface]=useState({show:false,active:true,hidden:false});
        const [mascot,setMascot]=useState({left:930,top:220,width:330,height:500});
        const [viewport,setViewport]=useState({width:innerWidth,height:innerHeight});
        useToolbarRenderSync(false);
        useEffect(()=>{
          window.testJourney.setSurface=setSurface; window.testJourney.clicks=0;
          window.testJourney.setVisible=setVisible; window.testJourney.setMascot=setMascot;
          const resize=()=>setViewport({width:innerWidth,height:innerHeight});
          window.addEventListener('resize',resize);return()=>window.removeEventListener('resize',resize);
        },[]);
        const ask=scene=>new Promise((resolve,reject)=>{
          window.testJourney.questions.push(scene);
          window.testJourney.pending=()=>window.testJourney.outcome==='error'?reject(Error('fixture')):resolve(window.testJourney.outcome==='success');
        });
        return <main style={{pointerEvents:'none'}}>
          <div id="mascot" style={{position:'fixed',...mascot,background:'#b68bd41c',borderRadius:80}}/>
          {visible&&<OfflineJourneyCard page={page} unreadCount={1} mascotRect={mascot} viewport={viewport} onAsk={ask}
            onRead={id=>window.testJourney.reads.push(id)} onOpenArchive={id=>window.testJourney.archives.push(id)}/>}
          {surface.show&&<InteractiveSurface regionId="fixture_surface" active={surface.active} hidden={surface.hidden} style={{position:'fixed',left:30,top:100,width:160,height:60}}>
            <button onClick={()=>window.testJourney.clicks++}>Shared control</button>
          </InteractiveSurface>}
          <input id="other-input" style={{position:'fixed',left:16,bottom:16,pointerEvents:'auto'}} aria-label="聊天输入"/>
        </main>;
      }
      createRoot(document.getElementById('root')).render(<React.StrictMode><Fixture/></React.StrictMode>);
    ` },
    bundle:true,format:'iife',jsx:'automatic',tsconfigRaw:{},
    outfile:join(fixture,'app.js'),define:{'process.env.NODE_ENV':'"development"'},
  });
  browser=await launchTestBrowser();
  const page=await browser.newPage({viewport:{width:1280,height:900}});
  const errors=[]; page.on('pageerror',error=>errors.push(String(error)));
  await page.setContent('<html><head><meta charset="utf-8"></head><body style="margin:0;background:#15111e;font-family:serif"><div id="root"></div></body></html>');
  await page.addStyleTag({content:readFileSync(join(fixture,'app.css'),'utf8')});
  await page.addScriptTag({content:readFileSync(join(fixture,'app.js'),'utf8')});
  const reminder=page.locator('.journey-reminder'),reader=page.locator('.journey-reader');
  const button=name=>page.getByRole('button',{name,exact:true});
  const scene=()=>page.locator('.journey-scene p').textContent();
  const clickWithRegisteredRegion=async locator=>{
    await locator.scrollIntoViewIfNeeded();
    const box=await locator.boundingBox();assert.ok(box,'control has no bounds');
    const point={x:box.x+box.width/2,y:box.y+box.height/2};
    await page.waitForFunction(({x,y})=>window.testJourney.regions.some(r=>r.behavior==='interactive'&&x>=r.bounds.x&&x<=r.bounds.x+r.bounds.width&&y>=r.bounds.y&&y<=r.bounds.y+r.bounds.height),point);
    await locator.click();
  };
  const assertBeside=async()=>{
    const a=await page.locator('.offline-journey').boundingBox(),b=await page.locator('#mascot').boundingBox();
    assert.ok(a.x+a.width<=b.x||a.x>=b.x+b.width||a.y+a.height<=b.y||a.y>=b.y+b.height,'journey overlaps character');
    const v=page.viewportSize();assert.ok(a.x>=0&&a.y>=0&&a.x+a.width<=v.width&&a.y+a.height<=v.height,'journey outside viewport');
  };
  await reminder.waitFor();assert.equal(await reader.count(),0,'must not auto-expand');await assertBeside();
  await clickWithRegisteredRegion(reminder);await reader.waitFor();await assertBeside();
  assert.equal(await scene(),'路边的小镇');assert.ok(await button('← 上一幕').isDisabled());
  await clickWithRegisteredRegion(button('下一幕 →'));assert.equal(await scene(),'风吹歪了路牌，她用魔法扶正。');
  await clickWithRegisteredRegion(button('← 上一幕'));assert.equal(await scene(),'路边的小镇');
  await clickWithRegisteredRegion(button('余韵'));assert.ok(await button('下一幕 →').isDisabled());
  await clickWithRegisteredRegion(button('第2幕'));await clickWithRegisteredRegion(button('收起旅途手记'));assert.equal(await reader.count(),0);
  await page.waitForFunction(()=>window.testJourney.regions.length===1);
  await clickWithRegisteredRegion(reminder);assert.equal(await scene(),'在面包店遇见了朋友。');
  await page.keyboard.press('ArrowLeft');assert.equal(await scene(),'风吹歪了路牌，她用魔法扶正。');
  await page.locator('#other-input').focus();await page.keyboard.press('ArrowRight');
  assert.equal(await scene(),'风吹歪了路牌，她用魔法扶正。','reader hijacked chat input keys');
  await reader.focus();await page.keyboard.press('Escape');assert.equal(await reader.count(),0);
  assert.ok(await reminder.evaluate(e=>e===document.activeElement));await clickWithRegisteredRegion(reminder);
  for(const outcome of ['busy','error','success']){
    await page.evaluate(value=>{window.testJourney.outcome=value;},outcome);
    await clickWithRegisteredRegion(button('聊聊这一幕'));assert.ok(await button('正在向伊蕾娜提问…').isDisabled());
    await page.evaluate(()=>window.testJourney.pending());
    if(outcome==='success')await reader.waitFor({state:'detached'});else await page.getByRole('status').waitFor();
  }
  assert.deepEqual(await page.evaluate(()=>window.testJourney.questions),Array(3).fill('风吹歪了路牌，她用魔法扶正。'));
  for(const scenario of [
    {size:{width:960,height:680},mascot:{left:20,top:100,width:330,height:500}},
    {size:{width:850,height:650},mascot:{left:500,top:85,width:330,height:500}},
    {size:{width:720,height:900},mascot:{left:190,top:390,width:330,height:400}},
  ]){
    await page.setViewportSize(scenario.size);await page.evaluate(rect=>window.testJourney.setMascot(rect),scenario.mascot);
    await clickWithRegisteredRegion(reminder);await assertBeside();await clickWithRegisteredRegion(button('缘起'));await clickWithRegisteredRegion(button('下一幕 →'));await clickWithRegisteredRegion(reminder);await assertBeside();
  }
  if(process.env.ELAINA_JOURNEY_SCREENSHOT){await clickWithRegisteredRegion(reminder);await page.screenshot({path:process.env.ELAINA_JOURNEY_SCREENSHOT});}
  await page.evaluate(()=>window.testJourney.setVisible(false));await reminder.waitFor({state:'detached'});
  await page.waitForFunction(()=>window.testJourney.regions.length===0&&window.testJourney.registry().length===0);
  await page.evaluate(()=>window.testJourney.setSurface({show:true,active:true,hidden:false}));
  await clickWithRegisteredRegion(button('Shared control'));
  assert.equal(await page.evaluate(()=>window.testJourney.clicks),1);
  await page.evaluate(()=>window.testJourney.setSurface({show:true,active:false,hidden:false}));
  await page.waitForFunction(()=>window.testJourney.regions.length===0);
  await page.evaluate(()=>window.testJourney.setSurface({show:true,active:true,hidden:true}));
  await page.waitForFunction(()=>window.testJourney.registry().length===0);
  await page.evaluate(()=>window.testJourney.setSurface({show:true,active:true,hidden:false}));
  await clickWithRegisteredRegion(button('Shared control'));
  await page.evaluate(()=>window.testJourney.setSurface({show:false,active:true,hidden:false}));
  await page.waitForFunction(()=>window.testJourney.regions.length===0);
  assert.equal(await page.evaluate(()=>window.testJourney.clicks),2);
  assert.deepEqual(errors,[]);
  console.log('Journey UI passed: starts collapsed; native region payload covers clicks; paging, tabs, collapse/reopen, scoped keys, ask success/busy/failure, no overlap at four layouts, registry cleanup, shared-surface active/hidden/unmount lifecycle.');
}finally{await browser?.close();rmSync(fixture,{recursive:true,force:true});}
