import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import { launchTestBrowser } from './lib/playwright-browser.mjs';
const web = join(dirname(fileURLToPath(import.meta.url)), '..');
const source = file => JSON.stringify(join(web, 'src', file).replaceAll('\\', '/'));
const fixture = mkdtempSync(join(tmpdir(), 'elaina-image-ui-'));
let browser;
try {
  await build({stdin:{resolveDir:web,loader:'tsx',contents:`
    import React,{useState,useEffect} from 'react';
    import {createRoot} from 'react-dom/client';
    import GeneratedImageCard from ${source('UI/GeneratedImageCard.tsx')};
    import {useGeneratedImages} from ${source('Service/useGeneratedImages.ts')};
    import {ModelRouteSelect} from ${source('UI/Settings/ModelRouteSelect.tsx')};
    import {useToolbarRenderSync} from ${source('Renderer/useToolbarRenderSync.ts')};
    const f=window.fixture={regions:[],callbacks:new Map(),listeners:new Map(),next:0};
    window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:(event,id)=>f.listeners.delete(id)};
    window.__TAURI_INTERNALS__={
      convertFileSrc:()=> 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a0R8AAAAASUVORK5CYII=',
      transformCallback:callback=>{const id=++f.next;f.callbacks.set(id,callback);return id;},
      invoke:async(name,args)=>{
        if(name==='dispatch_app_command'){f.regions=args.command.payload.hit_regions;return {ok:true,payload:null};}
        if(name==='plugin:event|listen'){f.listeners.set(args.handler,args);return args.handler;}
        if(name==='plugin:event|unlisten'){f.listeners.delete(args.eventId);return;}
        throw Error(name);
      }
    };
    f.emit=(id,source='capability.generate_image',status='finished')=>{
      for(const [handler,{event}] of f.listeners) if(event==='object-event') f.callbacks.get(handler)({payload:{id:'evt-'+id,source,status,payload:{ok:true,event:'image_generated',id,title:'画作 '+id,image_path:'C:/drawings/'+id+'.png',record_path:'C:/drawings/'+id+'.md'}}});
    };
    function Fixture(){
      const images=useGeneratedImages();const [route,setRoute]=useState({provider:'',model:''});const [show,setShow]=useState(true);
      useToolbarRenderSync(false);
      useEffect(()=>{f.route=route;f.count=images.drawings.length;f.setShow=setShow;},[route,images.drawings.length]);
      return <main style={{pointerEvents:'none'}}>
        <div style={{position:'fixed',left:20,bottom:15,pointerEvents:'auto'}}>
          <ModelRouteSelect name="image_primary" optional route={route} groups={[{provider:'Studio A',models:[{id:'same-image'}]},{provider:'Studio B',models:[{id:'same-image'}]}]} onChange={setRoute}/>
          <button onClick={images.show}>查看已保存画作</button>
        </div>
        <div id="mascot" style={{position:'fixed',left:930,top:220,width:330,height:500}}/>
        {show&&images.visible&&<GeneratedImageCard drawings={images.drawings} mascotRect={{left:930,top:220,width:330,height:500}} viewport={{width:1280,height:900}} onDismiss={images.dismiss}/>}
      </main>;
    }
    createRoot(document.getElementById('root')).render(<React.StrictMode><Fixture/></React.StrictMode>);
  `},bundle:true,format:'iife',jsx:'automatic',tsconfigRaw:{},outfile:join(fixture,'app.js'),define:{'process.env.NODE_ENV':'"development"'}});
  browser=await launchTestBrowser();
  const page=await browser.newPage({viewport:{width:1280,height:900}});
  const errors=[];page.on('pageerror',e=>errors.push(String(e)));
  await page.route('http://elaina.test/**',route=>route.fulfill({contentType:'text/html',body:'<html><head><meta charset="utf-8"></head><body><div id="root"></div></body></html>'}));
  await page.goto('http://elaina.test/');
  await page.addStyleTag({content:readFileSync(join(fixture,'app.css'),'utf8')});
  await page.addScriptTag({content:readFileSync(join(fixture,'app.js'),'utf8')});
  await page.waitForFunction(()=>window.fixture.listeners.size===1);
  // ModelRouteSelect is a Radix select: open the trigger, read the provider groups, pick options.
  const trigger=page.locator('[data-name="image_primary"]');
  const choose=async value=>{await trigger.click();await page.locator(`[role="option"][data-value='${value}']`).click();};
  await trigger.click();
  assert.deepEqual(await page.locator('[role="listbox"] [role="group"]').evaluateAll(groups=>groups.map(g=>document.getElementById(g.getAttribute('aria-labelledby'))?.textContent)),['Studio A','Studio B']);
  await page.keyboard.press('Escape');
  await choose(JSON.stringify(['Studio B','same-image']));
  assert.deepEqual(await page.evaluate(()=>window.fixture.route),{provider:'Studio B',model:'same-image'});
  await choose('');assert.deepEqual(await page.evaluate(()=>window.fixture.route),{provider:'',model:''});
  await page.evaluate(()=>window.fixture.emit('fake','other.source'));assert.equal(await page.locator('.journey-reminder').count(),0);
  await page.evaluate(()=>window.fixture.emit('one'));
  const reminder=page.locator('.journey-reminder'),reader=page.locator('.journey-reader');
  await reminder.waitFor();assert.equal(await reader.count(),0);
  const click=async locator=>{
    await locator.scrollIntoViewIfNeeded();const box=await locator.boundingBox();assert.ok(box);
    await page.waitForFunction(({x,y})=>window.fixture.regions.some(r=>r.behavior==='interactive'&&x>=r.bounds.x&&x<=r.bounds.x+r.bounds.width&&y>=r.bounds.y&&y<=r.bounds.y+r.bounds.height),{x:box.x+box.width/2,y:box.y+box.height/2});
    await locator.click();
  };
  await click(reminder);await reader.waitFor();
  const a=await page.locator('.generated-drawing').boundingBox(),b=await page.locator('#mascot').boundingBox();
  assert.ok(a.x+a.width<=b.x||a.x>=b.x+b.width||a.y+a.height<=b.y||a.y>=b.y+b.height);
  await page.waitForFunction(()=>document.querySelector('.drawing-image')?.complete);
  await page.keyboard.press('Escape');assert.equal(await reader.count(),0);
  await page.evaluate(()=>{window.fixture.emit('two');window.fixture.emit('two');});await page.waitForFunction(()=>window.fixture.count===2);
  await click(reminder);assert.equal(await page.locator('h2').textContent(),'画作 two');
  await click(page.getByRole('button',{name:'上一张',exact:true}));assert.equal(await page.locator('h2').textContent(),'画作 one');
  await click(page.getByRole('button',{name:'下一张',exact:true}));assert.equal(await page.locator('h2').textContent(),'画作 two');
  await click(page.getByRole('button',{name:'收好画作',exact:true}));await reminder.waitFor({state:'detached'});await page.waitForFunction(()=>window.fixture.regions.length===0);
  assert.equal(await page.evaluate(()=>JSON.parse(localStorage.getItem('elaina.generatedDrawings.v1')).length),2);
  await page.getByRole('button',{name:'查看已保存画作'}).click();await reminder.waitFor();
  await page.evaluate(()=>window.fixture.setShow(false));await page.waitForFunction(()=>window.fixture.regions.length===0);
  assert.deepEqual(errors,[]);
  console.log('Image UI passed: grouped optional route, validated event, event dedupe, starts collapsed, native hit regions, preview/paging, Escape, dismiss, storage, unmount cleanup.');
} finally {await browser?.close();rmSync(fixture,{recursive:true,force:true});}
