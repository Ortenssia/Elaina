import assert from 'node:assert/strict';
import {mkdtempSync,readFileSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {build} from 'esbuild';
import { launchTestBrowser } from './lib/playwright-browser.mjs';
const web=join(dirname(fileURLToPath(import.meta.url)),'..');
const source=name=>JSON.stringify(join(web,'src',name).replaceAll('\\','/'));
const fixture=mkdtempSync(join(tmpdir(),'elaina-window-controls-'));
let browser;
try {
  await build({stdin:{resolveDir:web,loader:'tsx',contents:`
    import React,{useState}from'react';import{createRoot}from'react-dom/client';
    import ControlBar from ${source('UI/ControlBar.tsx')};
    import InteractiveSurface from ${source('Renderer/InteractiveSurface.tsx')};
    import{useToolbarRenderSync}from ${source('Renderer/useToolbarRenderSync.ts')};
    const test=window.testControls={regions:[],commands:[],hover:[],quit:0};
    window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'main'},currentWebview:{label:'main'}},invoke:async(name,args)=>{
      if(name==='dispatch_app_command'){test.regions=args.command.payload.hit_regions;return{ok:true,payload:null};}
      test.commands.push(name);return;
    }};
    function Fixture(){
      const[visible,setVisible]=useState(false),[offset,setOffset]=useState(0);test.setVisible=setVisible;test.setOffset=setOffset;
      useToolbarRenderSync(false);
      return <><button id="outside">外部焦点</button><InteractiveSurface regionId="draggable_wrapper_controlBar" active={visible}
        style={{position:'absolute',left:120+offset,top:220,width:340,height:64}}>
        <ControlBar isControlsVisible={visible} keyboardOpen={false} voiceEnabled={false} micActive={false} cameraOpen={false} showSettings={false}
          onToggleKeyboard={()=>{}} onToggleVoice={()=>{}} onToggleMic={()=>{}} onToggleCamera={()=>{}} onToggleSettings={()=>{}}
          onQuit={()=>test.quit++} onMouseDown={()=>{}} onHoverChange={value=>test.hover.push(value)}/>
      </InteractiveSurface></>;
    }
    createRoot(document.getElementById('root')).render(<React.StrictMode><Fixture/></React.StrictMode>);
  `},bundle:true,format:'iife',jsx:'automatic',tsconfigRaw:{},outfile:join(fixture,'app.js'),define:{'process.env.NODE_ENV':'"development"'}});
  browser=await launchTestBrowser();
  const page=await browser.newPage({viewport:{width:850,height:650}});
  const errors=[];page.on('pageerror',e=>errors.push(String(e)));
  await page.setContent('<div id="root"></div>');
  const cssFile=readFileSync(join(web,'dist/index.html'),'utf8').match(/<link[^>]+href="\/assets\/([^"/]+\.css)"/)?.[1];
  assert.ok(cssFile,'build Web first');
  // Checks run offline, so the remote font import would fail the style tag.
  await page.addStyleTag({content:readFileSync(join(web,'dist/assets',cssFile),'utf8').replace(/@import\s*(?:url\()?(["'])https?:.*?\1\)?;/g,'')});
  await page.addScriptTag({content:readFileSync(join(fixture,'app.js'),'utf8')});
  const controls=page.locator('[aria-label="窗口控制"]');await controls.waitFor({state:'attached'});
  assert.equal(await page.locator('[data-native-interactive]').count(),1,'controls added a separate native surface');
  assert.equal(await page.getByRole('button',{name:'最小化窗口',exact:true}).count(),0,'hidden buttons remain accessible');
  await page.locator('#outside').focus();
  await controls.locator('button').first().evaluate(el=>el.focus());
  assert.equal(await page.evaluate(()=>document.activeElement.id),'outside','hidden buttons still accept focus');
  await page.waitForFunction(()=>window.testControls.regions.length===0);
  await page.evaluate(()=>window.testControls.setVisible(true));
  await page.getByRole('button',{name:'最小化窗口',exact:true}).waitFor();
  // Wait for the existing control bar entrance animation before checking bounds.
  await page.waitForFunction(()=>getComputedStyle(document.querySelector('[aria-label="窗口控制"]')).opacity==='1');
  const click=async name=>{
    const button=page.getByRole('button',{name,exact:true});const box=await button.boundingBox();assert.ok(box);
    const point={x:box.x+box.width/2,y:box.y+box.height/2};
    await page.waitForFunction(({x,y})=>window.testControls.regions.some(r=>x>=r.bounds.x&&x<=r.bounds.x+r.bounds.width&&y>=r.bounds.y&&y<=r.bounds.y+r.bounds.height),point);
    await button.click();
  };
  for(const name of ['最小化窗口','最大化或还原窗口','退出应用']) await click(name);
  // The controls also read the maximized state; the buttons must send exactly these actions.
  const commands=await page.evaluate(()=>window.testControls.commands);
  assert.ok(commands.includes('plugin:window|is_maximized'),'controls did not observe the maximized state');
  assert.deepEqual(commands.filter(command=>command!=='plugin:window|is_maximized'),['plugin:window|minimize','plugin:window|toggle_maximize']);
  assert.equal(await page.evaluate(()=>window.testControls.quit),1);
  const outer=await page.locator('[data-native-interactive]').boundingBox();
  for(const button of await controls.locator('button').all()){
    const box=await button.boundingBox();assert.ok(box.x>=outer.x&&box.x+box.width<=outer.x+outer.width,'button overflows 340px bar');
  }
  const before=await controls.boundingBox();await page.evaluate(()=>window.testControls.setOffset(45));
  await page.waitForFunction(x=>Math.abs(document.querySelector('[aria-label="窗口控制"]').getBoundingClientRect().left-x-45)<1,before.x);
  await click('最小化窗口');
  assert.ok((await page.evaluate(()=>window.testControls.hover)).includes(true));
  await page.mouse.move(10,100);assert.ok((await page.evaluate(()=>window.testControls.hover)).includes(false));
  await page.evaluate(()=>window.testControls.setVisible(false));await page.waitForFunction(()=>window.testControls.regions.length===0);
  assert.equal(await page.getByRole('button',{name:'退出应用',exact:true}).count(),0);
  assert.deepEqual(errors,[]);
  console.log('Window controls UI passed: single shared surface, hidden/inert/no hit regions, hover ownership, native actions, 340px fit, following moved toolbar, hide cleanup.');
}finally{await browser?.close();rmSync(fixture,{recursive:true,force:true});}
