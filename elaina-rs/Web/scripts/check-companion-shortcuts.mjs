import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
const { chromium } = createRequire(import.meta.url)('playwright');
const web = join(dirname(fileURLToPath(import.meta.url)), '..');
const source = name => JSON.stringify(join(web, 'src', name).replaceAll('\\', '/'));
const fixture = mkdtempSync(join(tmpdir(), 'elaina-shortcuts-'));
let browser;
try {
  await build({stdin:{resolveDir:web,loader:'tsx',contents:`
    import React,{useState}from'react';import{createRoot}from'react-dom/client';
    import ChatPanel from ${source('UI/ChatPanel.tsx')};
    import{useCompanionInput}from ${source('Service/useCompanionInput.ts')};
    import{useCompanionShortcuts}from ${source('Service/useCompanionShortcuts.ts')};
    import{useConfirmable}from ${source('UI/Settings/useConfirmable.tsx')};
    import{isDismissKey}from ${source('Service/companionKeys.ts')};
    const callbacks=new Map(),listeners=new Map();let id=0;
    const test=window.testInput={sent:[],outer:0,acks:0,notices:[],resolve:null,reject:null};
    const broadcast=(name,payload)=>{for(const [id,l]of listeners)if(l.event===name)callbacks.get(l.handler)?.({event:name,id,payload});};
    test.broadcast=broadcast;let requestId=0;test.summon=(force_open=false)=>broadcast("companion-summon",{id:++requestId,force_open});
    window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:()=>{}};
    window.__TAURI_INTERNALS__={transformCallback:fn=>{callbacks.set(++id,fn);return id;},unregisterCallback:()=>{},invoke:async(name,args)=>{
      if(name==='plugin:event|listen'){listeners.set(++id,args);return id;}
      if(name==='plugin:event|unlisten'){listeners.delete(args.eventId);return;}
      if(name==='plugin:event|emit'){
        if(args.event==='companion-shortcuts-ready')test.listenerReady=true;
        if(args.event==='companion-summon-handled')test.acks++;
        return;
      }throw Error(name);
    }};
    const send=text=>new Promise((resolve,reject)=>{test.sent.push(text);test.resolve=resolve;test.reject=reject;});
    function Main(){
      const input=useCompanionInput();const[open,setOpen]=useState(false),[ready,setReady]=useState(false),[panel,setPanel]=useState(false);
      const{confirmAction,ConfirmDialog}=useConfirmable();test.confirm=confirmAction;
      test.setReady=setReady;test.setPanel=setPanel;test.setOpen=setOpen;test.input=input;
      useCompanionShortcuts({ready,keyboardOpen:open,onKeyboardOpenChange:setOpen,onDismiss:()=>{if(panel)setPanel(false);else if(open)setOpen(false);else test.outer++;},onNotice:m=>test.notices.push(m)});
      return <>{ConfirmDialog}<span id="open">{String(open)}</span><span id="panel">{String(panel)}</span>
        {panel&&<section onKeyDown={e=>{if(isDismissKey(e.nativeEvent)){e.preventDefault();e.stopPropagation();setPanel(false);}}}><button id="inner">Inner panel</button></section>}
        <div style={{display:open?'block':'none'}}><ChatPanel keyboardOpen={open} inputText={input.inputText} submissionLocked={false} mediaBusy={false}
          onInputChange={input.setInputText} onRecallInput={input.recallInput} onSend={()=>void input.submitInput(send)} onDesktopVision={()=>{}} onOpenHistory={()=>{}}/></div>
      </>;
    }
    function Fixture(){const[key,setKey]=useState(0);test.remount=()=>setKey(k=>k+1);return <Main key={key}/>;}
    createRoot(document.getElementById('root')).render(<React.StrictMode><Fixture/></React.StrictMode>);
  `},bundle:true,format:'iife',jsx:'automatic',tsconfigRaw:{},outfile:join(fixture,'app.js'),define:{'process.env.NODE_ENV':'"development"'}});
  browser=await chromium.launch({headless:true});
  const page=await browser.newPage();
  const errors=[];page.on('pageerror',e=>errors.push(String(e)));
  // HTTP origin is needed for actual localStorage persistence tests.
  await page.route('http://companion.test/**',route=>route.fulfill({contentType:'text/html',body:'<div id="root"></div>'}));
  await page.goto('http://companion.test/');
  await page.addScriptTag({content:readFileSync(join(fixture,'app.js'),'utf8')});
  const input=page.locator('#companion-chat-input');
  const value=()=>input.inputValue();
  const open=async()=>{await page.keyboard.press('Control+Space');await page.waitForFunction(()=>document.activeElement?.id==='companion-chat-input');};
  await page.waitForFunction(()=>window.testInput.listenerReady);
  await page.evaluate(()=>window.testInput.summon(true));
  assert.equal(await page.locator('#open').textContent(),'false','summon ignored loading barrier');
  await page.evaluate(()=>window.testInput.summon(false));
  await page.evaluate(()=>window.testInput.setReady(true));
  await page.waitForFunction(()=>window.testInput.acks>0);
  assert.equal(await page.locator('#open').textContent(),'false','two queued presses should cancel');
  await page.evaluate(()=>window.testInput.summon(true));
  await page.waitForFunction(()=>document.activeElement?.id==='companion-chat-input');
  await page.waitForFunction(()=>window.testInput.acks>0);
  for(const text of ['第一条','第二条']){
    await input.fill(text);await page.keyboard.press('Enter');
    await page.waitForFunction(()=>typeof window.testInput.resolve==='function');
    await page.evaluate(()=>{window.testInput.resolve(true);window.testInput.resolve=null;});
    await page.waitForFunction(()=>document.querySelector('input').value==='');
  }
  await input.fill('未发送的草稿');
  await page.keyboard.press('ArrowUp');assert.equal(await value(),'第二条');
  await page.keyboard.press('ArrowUp');assert.equal(await value(),'第一条');
  await page.keyboard.press('ArrowUp');assert.equal(await value(),'第一条');
  await page.keyboard.press('ArrowDown');assert.equal(await value(),'第二条');
  await page.keyboard.press('ArrowDown');assert.equal(await value(),'未发送的草稿');
  await page.keyboard.press('ArrowDown');assert.equal(await value(),'未发送的草稿');
  await page.keyboard.press('Escape');assert.equal(await page.locator('#open').textContent(),'false');
  await open();assert.equal(await value(),'未发送的草稿');
  await page.keyboard.press('Control+Space');assert.equal(await page.locator('#open').textContent(),'false','second press should close');
  await open();assert.equal(await value(),'未发送的草稿');
  await page.evaluate(()=>window.testInput.broadcast('companion-shortcut-status',{state:'supported',message:''}));
  await page.keyboard.press('Control+Space');assert.equal(await page.locator('#open').textContent(),'true','DOM must not duplicate a registered global hotkey');
  await page.evaluate(()=>window.testInput.summon(false));
  await page.waitForFunction(()=>document.querySelector('#open').textContent==='false');
  await page.evaluate(()=>window.testInput.broadcast('companion-summon',{id:4,force_open:false}));
  assert.equal(await page.locator('#open').textContent(),'false','replayed delivery toggled again');
  await page.evaluate(()=>window.testInput.summon(true));
  await page.waitForFunction(()=>document.activeElement?.id==='companion-chat-input');
  await page.evaluate(()=>window.testInput.summon(true));
  assert.equal(await page.locator('#open').textContent(),'true','restoring from another app should keep input open');
  await page.evaluate(()=>window.testInput.broadcast('companion-shortcut-status',{state:'degraded',message:'local fallback'}));
  await page.evaluate(()=>{
    for(let i=0;i<2;i++) window.dispatchEvent(new KeyboardEvent('keydown',{code:'Space',key:' ',ctrlKey:true,bubbles:true,cancelable:true}));
  });
  assert.equal(await page.locator('#open').textContent(),'true','two rapid presses should retain starting state');
  await page.evaluate(()=>window.dispatchEvent(new KeyboardEvent('keydown',{code:'Space',ctrlKey:true,repeat:true,cancelable:true})));
  assert.equal(await page.locator('#open').textContent(),'true','held hotkey must not toggle');
  await page.keyboard.press('ArrowUp');await input.fill('编辑过的历史');
  await page.keyboard.press('Escape');await open();assert.equal(await value(),'编辑过的历史');
  await page.keyboard.press('ArrowDown');assert.equal(await value(),'未发送的草稿');
  const key=async properties=>input.evaluate((el,properties)=>el.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,cancelable:true,...properties})),properties);
  await key({key:'ArrowUp',code:'Numpad8',isComposing:true});assert.equal(await value(),'未发送的草稿');
  await key({key:'Enter',code:'Enter',isComposing:true});assert.equal(await page.evaluate(()=>window.testInput.sent.length),2);
  await key({key:'Enter',code:'Enter',keyCode:229});assert.equal(await page.evaluate(()=>window.testInput.sent.length),2);
  assert.equal(await key({key:'8',code:'Numpad8'}),true,'NumLock digit was intercepted');
  await key({key:'ArrowUp',code:'Numpad8'});assert.equal(await value(),'第二条');
  await key({key:'ArrowDown',code:'Numpad2'});assert.equal(await value(),'未发送的草稿');
  await page.keyboard.press('Enter');await page.evaluate(()=>window.testInput.resolve(false));
  assert.equal(await value(),'未发送的草稿','rejected send lost draft');
  await page.keyboard.press('Enter');await input.fill('等待时新写的草稿');
  await page.getByRole('button',{name:'诉说',exact:true}).click();
  assert.equal(await page.evaluate(()=>window.testInput.sent.length),4,'concurrent send was duplicated');
  await page.evaluate(async()=>{window.testInput.resolve(true);await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));});assert.equal(await value(),'等待时新写的草稿');await input.focus();
  await page.keyboard.press('ArrowUp');assert.equal(await value(),'未发送的草稿');
  await page.keyboard.press('Enter');await page.evaluate(async()=>{window.testInput.resolve(true);await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));});
  assert.equal(await value(),'等待时新写的草稿','sending recalled text lost original draft');
  await page.keyboard.press('ArrowUp');assert.equal(await value(),'未发送的草稿');
  await page.keyboard.press('ArrowUp');assert.equal(await value(),'第二条','duplicate history entry was retained');
  await page.keyboard.press('ArrowDown');await page.keyboard.press('ArrowDown');
  await page.evaluate(()=>window.testInput.remount());
  await page.waitForFunction(()=>document.getElementById('open').textContent==='false');
  await page.evaluate(()=>window.testInput.setReady(true));await open();
  assert.equal(await value(),'等待时新写的草稿','WebView recreation lost draft');
  await page.keyboard.press('ArrowUp');assert.equal(await value(),'未发送的草稿','recreation lost recall');
  await page.keyboard.press('ArrowDown');
  await page.evaluate(()=>{void window.testInput.confirm('确认测试').then(result=>window.testInput.confirmed=result);});
  await page.getByRole('button',{name:'取消',exact:true}).waitFor();
  await page.keyboard.press('Escape');
  assert.equal(await page.evaluate(()=>window.testInput.confirmed),false);
  assert.equal(await page.locator('#open').textContent(),'true','modal dismissal closed input too');
  await page.evaluate(()=>window.testInput.setPanel(true));await page.locator('#inner').focus();
  await page.keyboard.press('Escape');assert.equal(await page.locator('#panel').textContent(),'false');
  assert.equal(await page.locator('#open').textContent(),'true','Escape closed two layers');
  await page.keyboard.press('Escape');assert.equal(await page.locator('#open').textContent(),'false');
  await page.evaluate(()=>window.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',repeat:true})));
  assert.equal(await page.evaluate(()=>window.testInput.outer),0);
  await page.keyboard.press('Escape');assert.equal(await page.evaluate(()=>window.testInput.outer),1);
  await page.evaluate(()=>window.testInput.summon(true));
  await page.waitForFunction(()=>document.activeElement?.id==='companion-chat-input');
  await page.evaluate(()=>window.testInput.broadcast('companion-shortcut-status',{state:'degraded',message:'fixture registration unavailable'}));
  assert.ok((await page.evaluate(()=>window.testInput.notices)).includes('fixture registration unavailable'));
  await page.evaluate(async()=>{
    for(let i=0;i<55;i++){window.testInput.input.setInputText('record-'+i);await window.testInput.input.submitInput(async()=>true);}
  });
  assert.equal(await page.evaluate(()=>JSON.parse(localStorage.getItem('elaina.companion.input.v1')).history.length),50);
  assert.deepEqual(errors,[]);
  console.log('Companion shortcuts/input passed: loading-time toggle cancellation, native/DOM dedupe, replay-safe ACK, repeated press toggle, forced restore, repeat-safe layered Escape, focus, retained drafts/recreation, recall bounds/NumPad, IME, failed send, concurrent send/edit safety, shared buttons and Enter, bounded history, degraded status.');
}finally{await browser?.close();rmSync(fixture,{recursive:true,force:true});}
