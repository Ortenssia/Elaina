import {readFileSync,writeFileSync,mkdtempSync,existsSync,rmSync} from 'node:fs';
import {resolve,join,sep,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {tmpdir} from 'node:os';
import {createServer} from 'node:http';
import {spawn} from 'node:child_process';
import {build} from 'vite';

// Actual controls, settings controller and command bus; isolated mock persistence.
const web=resolve(dirname(fileURLToPath(import.meta.url)),'..');
const fixture=mkdtempSync(join(tmpdir(),'elaina-budgets-'));
const source=(file)=>JSON.stringify(join(web,'src',file).replaceAll('\\','/'));
const browser=process.env.ELAINA_TEST_BROWSER||(process.platform==='win32'
 ?join(process.env['ProgramFiles(x86)'],'Microsoft/Edge/Application/msedge.exe'):'chromium');
const screenshot=process.env.ELAINA_BUDGET_SCREENSHOT;
// Use the real production stylesheet; fixture roots change Tailwind discovery.
const assets=join(web,'dist/assets');
const css=readFileSync(join(assets,readFileSync(join(web,'dist/index.html'),'utf8').match(/<link[^>]+href="\/assets\/([^"/]+\.css)"/)[1]));
writeFileSync(join(fixture,'index.html'),'<html><head><meta charset="utf-8"><link rel="stylesheet" href="/settings.css"></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>');
writeFileSync(join(fixture,'entry.tsx'),`
import React,{useState} from 'react';import{createRoot}from'react-dom/client';
import{SettingsTabGeneral}from ${source('UI/Settings/SettingsTabGeneral.tsx')};
import{useSettingsController}from ${source('Service/useSettingsController.ts')};

const noOp=()=>{};const notices=[];const notice=(text)=>notices.push(text);const confirmAction=async()=>true;
let saved={
 reason_primary:{provider:'MainmodelAPI',model:'deepseek-flash'},reason_backup:{provider:'MainmodelAPI',model:'deepseek-flash'},
 vision_primary:{provider:'MainmodelAPI',model:'vision-fixture'},asr_primary:{provider:'',model:''},tts_primary:{provider:'fixture-tts',model:'default'},
 providers:{MainmodelAPI:{base_url:'https://example.invalid/v1',api_key:'fixture',timeout_seconds:60,max_tokens:3000,temperature:0.5},
 Backup:{base_url:'https://example.invalid/v1',api_key:'fixture',timeout_seconds:45,max_tokens:2000,temperature:0.2}},
 companion:{skin:'',dialogue:{expansionBias:'balanced',speechLookahead:2},roast:{intervalMinutes:5},alarm_sound:'existing.wav',session_id:'default',mic_mode:'quick',interaction_language:'zh'},
 stardust:{maxBeats:4,speechLookahead:2,worldBookMaxEntries:6,worldBookMaxChars:1800,styleExampleMax:2},traveler:{name:'fixture',persona:''},
 memory:{contextWindowTokens:8192,reservedOutputTokens:1200,systemPromptTokens:1200,minDialogueTokens:500,factsRatio:0.15,loreRatio:0.25,relevantHistoryRatio:0.3,maxLoreChars:3500,maxLoreEntries:16,embeddingProvider:'keep',embeddingModel:'keep-model'},
 agent_runtime:{max_iterations:10,sandbox_dirs:['keep'],execution:{timeout_seconds:123},memory:{max_entries:789}}
};
let writes=0,draft,ctl;
window.__TAURI_INTERNALS__={transformCallback:()=>1,unregisterCallback:noOp,invoke:async(name,args)=>{
 if(name.startsWith('plugin:event|'))return 1;
 if(name!=='dispatch_app_command')throw Error(name);const c=args.command;
 if(c.payload.scope==='runtime_config')return{ok:true,payload:structuredClone(saved)};
 if(c.payload.scope==='model_catalog')return{ok:true,payload:{providers:[]}};
 if(c.payload.scope==='proactive_visual_roast_grant')return{ok:true,payload:{enabled:false}};
 if(c.payload.action==='save_runtime_config'){
  if(c.kind!=='settings_write'||c.source!=='ui.frontend')throw Error('wrong command');
  saved=JSON.parse(JSON.stringify(c.payload.config));if(saved.memory.requestContextWindowTokens===null)delete saved.memory.requestContextWindowTokens;
  writes++;return{ok:true,payload:{success:true}};
 }throw Error('unexpected '+JSON.stringify(c.payload));
}};
const nav={getEditableConfig:()=>({chapters:[],tabs:{}}),updateCustomConfig:noOp,resetToDefault:noOp,customConfig:null};
function Fixture(){
 const[config,setRuntimeConfig]=useState(()=>structuredClone(saved));draft=config;
 ctl=useSettingsController({runtime:{snapshot:{runtimeConfig:config,selectedSkinPath:''},setRuntimeConfig,
 setCharacterState:noOp,setSkins:noOp,setCurrentSkinPath:noOp,setSelectedSkinPath:noOp,setMemoryCounts:noOp,setLoreEntries:noOp,setTtsServices:noOp,setTtsServiceBusy:noOp},
 showSettings:false,setMascotMood:noOp,showSystemNotice:notice,confirmAction});
 return <main className="elaina-settings" style={{background:'#180f2b',color:'var(--elaina-text-main)',padding:24,maxWidth:800,margin:'auto',height:'100vh',overflow:'auto'}}>
 <h1 style={{color:'var(--elaina-gold)',marginBottom:16}}>☽ 星仪调律</h1>
 <SettingsTabGeneral tab="preferences" runtimeConfig={config} registeredProviders={[]} registeredCapabilities={[]}
 catalog={ctl.models.catalog} catalogLoading={false} syncingState={{}} syncingAll={false} ttsProviderMatrix={[]}
 onUpdateMemoryBudget={ctl.memory.updateBudget} onUpdateAgentLimit={ctl.memory.updateAgentLimit}
 onUpdateProvider={ctl.providers.updateProvider} onUpdateCompanion={ctl.lumos.updateCompanion}
 onRouteModelOptions={ctl.models.routeModelOptions} onRouteModelGroups={ctl.models.routeModelGroups}
 onUpdateRoute={ctl.models.updateRoute} onAddProvider={noOp} onDeleteProvider={noOp} onRenameProvider={noOp}
 onSyncProvider={noOp} onSyncAllProviders={noOp} onCommitManualModel={noOp} catalogEntryFor={ctl.models.catalogEntryFor}
 getTtsCatalogEntry={ctl.models.getTtsCatalogEntry} onActivateTtsProvider={noOp} ttsActivationState={null}
 voiceRuntimeMode={ctl.tts.runtimeMode} ttsServiceBusy={false} navigationProps={nav}/>
 <button id="flush" onClick={()=>void ctl.autoSave.flush(config)}>测试关闭前刷新</button>
 <button id="reload" onClick={()=>setRuntimeConfig(structuredClone(saved))}>重新读取</button></main>;
}
createRoot(document.getElementById('root')).render(<Fixture/>);
const wait=async(fn)=>{for(let i=0;i<150;i++){if(fn())return;await new Promise(r=>setTimeout(r,20));}throw Error('condition timeout');};
const assert=(v,message)=>{if(!v)throw Error(message);};
const field=(label)=>{const l=Array.from(document.querySelectorAll('label')).find(l=>l.textContent.startsWith(label));return l&&document.getElementById(l.htmlFor);};
const input=async(label,value)=>{const e=field(label);assert(e,'missing '+label);Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,value);e.dispatchEvent(new Event('input',{bubbles:true}));await new Promise(r=>setTimeout(r,25));};
const cap=()=>Array.from(document.querySelectorAll('input[type=checkbox]')).find(e=>e.parentElement.textContent.includes('手动限制完整请求'));
const click=(id)=>document.getElementById(id).click();
(async()=>{
 await wait(()=>field('记忆选取总预算'));assert(!cap().checked,'default cap enabled');
 assert(!document.body.textContent.includes('闹钟铃声')&&!document.body.textContent.includes('existing.wav'),'reminder still in preferences');
 for(const e of document.querySelectorAll('details'))e.open=true;
 for(const[label,value]of [['记忆选取总预算','16384'],['输出预留','2400'],['系统提示词预留','1800'],['事实分配比例','40'],['世界书分配比例','30'],['相关历史分配比例','50'],['历史对话最低预留','750'],['世界书字符上限','6000'],['世界书条目上限','24'],['MainmodelAPI · deepseek-flash 最大输出','4096'],['MainmodelAPI · deepseek-flash 等待时间','90'],['MainmodelAPI · vision-fixture 最大输出','1800'],['单轮工具调用上限','24']])await input(label,value);
 document.querySelector('[aria-label="增加MainmodelAPI · deepseek-flash 采样温度"]').click();await wait(()=>draft.providers.MainmodelAPI.model_parameters?.['deepseek-flash']?.temperature===0.55);
 cap().click();await wait(()=>field('完整请求上限'));click('flush');await wait(()=>ctl.autoSave.state.phase==='invalid');assert(writes===0,'blank cap persisted');
 await input('完整请求上限','1000');click('flush');await new Promise(r=>setTimeout(r,30));assert(writes===0,'impossible cap persisted');
 await input('完整请求上限','65536');click('flush');await wait(()=>writes===1);click('reload');await wait(()=>draft.memory.requestContextWindowTokens===65536);
 assert(saved.memory.contextWindowTokens===16384&&saved.memory.factsRatio===0.4&&saved.memory.loreRatio===0.3&&saved.memory.relevantHistoryRatio===0.5,'memory not saved');
 assert(saved.memory.maxLoreChars===6000&&saved.memory.maxLoreEntries===24&&saved.memory.minDialogueTokens===750,'lore/history not saved');
 assert(saved.memory.embeddingProvider==='keep'&&saved.memory.embeddingModel==='keep-model','embedding overwritten');
 assert(saved.providers.MainmodelAPI.model_parameters['deepseek-flash'].max_tokens===4096&&saved.providers.MainmodelAPI.model_parameters['deepseek-flash'].timeout_seconds===90&&saved.providers.MainmodelAPI.model_parameters['deepseek-flash'].temperature===0.55,'provider not saved');
 assert(saved.providers.Backup.max_tokens===2000&&saved.providers.MainmodelAPI.max_tokens===3000,'legacy defaults overwritten');
 assert(document.querySelectorAll('[data-model-parameters]').length===2,'shared model not deduplicated or unused provider shown');
 assert(field('MainmodelAPI · vision-fixture 最大输出').value==='1800','other model inherited modified parameters');

 assert(saved.agent_runtime.max_iterations===24&&saved.agent_runtime.sandbox_dirs[0]==='keep'&&saved.agent_runtime.memory.max_entries===789,'agent overwritten');
 assert(saved.companion.alarm_sound==='existing.wav','sound overwritten');
 cap().click();await wait(()=>!field('完整请求上限'));click('flush');await wait(()=>writes===2);assert(!('requestContextWindowTokens'in saved.memory),'cap not cleared');
 click('reload');await wait(()=>!cap().checked);
 await input('MainmodelAPI · deepseek-flash 最大输出','');click('flush');await new Promise(r=>setTimeout(r,30));assert(writes===2,'empty output persisted');
 click('reload');await wait(()=>field('MainmodelAPI · deepseek-flash 最大输出').value==='4096');
 assert(getComputedStyle(field('MainmodelAPI · deepseek-flash 采样温度')).appearance==='textfield','native number chrome');
 assert(getComputedStyle(document.querySelector('[aria-label="增加MainmodelAPI · deepseek-flash 采样温度"]')).width==='32px','production control styles missing');
 Array.from(document.querySelectorAll('button')).find(b=>b.textContent==='语言与回应').click();await wait(()=>document.querySelector('[role="combobox"]'));
 assert(!document.querySelector('select'),'a native select (system-drawn list) remains');
 document.querySelector('[role="combobox"]').click();await wait(()=>document.querySelector('[role="listbox"] [role="option"]'),'select list did not open');
 const list=document.querySelector('[role="listbox"]');assert(!/rgba\(0, 0, 0, 0\)|transparent/.test(getComputedStyle(list).backgroundColor),'select list is not themed');
 list.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await wait(()=>!document.querySelector('[role="listbox"]'));
 Array.from(document.querySelectorAll('button')).find(b=>b.textContent==='对话预算').click();await wait(()=>field('MainmodelAPI · deepseek-flash 采样温度'));
 for(const e of document.querySelectorAll('details'))e.open=false;
 field('MainmodelAPI · deepseek-flash 采样温度').scrollIntoView({block:'center'});
 const primaryCard=Array.from(document.querySelectorAll('[data-model-parameters]')).find(e=>e.getAttribute('data-model-parameters')==='MainmodelAPI · deepseek-flash');
 primaryCard.querySelector('button').click();await wait(()=>field('MainmodelAPI · deepseek-flash 最大输出').value==='3000');
 click('flush');await wait(()=>writes===3);assert(!saved.providers.MainmodelAPI.model_parameters['deepseek-flash'],'reset override not removed');
 assert(saved.providers.MainmodelAPI.model_parameters['vision-fixture'].max_tokens===1800,'reset removed another model');
 const p=document.createElement('pre');p.id='evidence';p.textContent=JSON.stringify({passed:true,writes,checks:['real settings controller flush/readback','unset and explicit caps','invalid and blank inputs','memory ratios and lore','per-model independent values and shared-use dedupe','single-model reset preserves other overrides','agent and audio preservation','themed number fields and in-page select lists']});document.body.append(p);
})().catch(e=>{const p=document.createElement('pre');p.id='evidence';p.textContent=JSON.stringify({passed:false,error:String(e),notices});document.body.append(p);});
`);
let server;
const profile=mkdtempSync(join(tmpdir(),'elaina-budget-browser-'));
try {
 const out=join(fixture,'dist');await build({root:fixture,configFile:join(web,'vite.config.ts'),logLevel:'warn',build:{outDir:out,emptyOutDir:true,rollupOptions:{input:{index:join(fixture,'index.html')}}}});
 server=createServer((req,res)=>{const url=new URL(req.url,'http://localhost');if(url.pathname==='/settings.css'){res.setHeader('Content-Type','text/css');return res.end(css);}const file=resolve(out,'.'+(url.pathname==='/'?'/index.html':url.pathname));if(!file.startsWith(out+sep)||!existsSync(file)){res.writeHead(404);return res.end();}res.setHeader('Content-Type',file.endsWith('.js')?'application/javascript':file.endsWith('.css')?'text/css':'text/html');res.end(readFileSync(file));});
 await new Promise(r=>server.listen(0,'127.0.0.1',r));let output='',errors='';
 await new Promise((done,fail)=>{const child=spawn(browser,['--headless=new','--disable-gpu','--no-first-run','--disable-background-networking', '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1','--user-data-dir='+profile,'--virtual-time-budget=12000','--window-size=1000,1100',...(screenshot?['--screenshot='+screenshot]:[]),'--dump-dom',`http://127.0.0.1:${server.address().port}/`],{windowsHide:true,stdio:['ignore','pipe','pipe']});child.stdout.on('data',b=>output+=b);child.stderr.on('data',b=>errors+=b);child.on('error',fail);const timer=setTimeout(()=>{child.kill();fail(Error('browser timeout'));},45000);child.on('close',code=>{clearTimeout(timer);code===0?done():fail(Error('browser exit '+code));});});
 const match=output.match(/<pre id="evidence">([^<]+)<\/pre>/);if(!match)throw Error('No browser evidence: '+errors.slice(-1000));
 const result=JSON.parse(match[1].replaceAll('&amp;','&').replaceAll('&quot;','"').replaceAll('&gt;','>').replaceAll('&lt;','<'));console.log(JSON.stringify(result,null,2));if(!result.passed)throw Error(result.error);
} finally {
 if(server)await new Promise(r=>server.close(r));for(const p of [fixture,profile])try{rmSync(p,{recursive:true,force:true,maxRetries:5,retryDelay:100});}catch{}
}
