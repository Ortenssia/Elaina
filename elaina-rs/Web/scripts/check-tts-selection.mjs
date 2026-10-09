import { runDomFixture } from './lib/dom-fixture.mjs';
import {readFileSync,writeFileSync,mkdtempSync} from 'node:fs';
import {resolve,join,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {tmpdir} from 'node:os';

// Actual controls, settings controller and command bus; isolated mock persistence.
const web=resolve(dirname(fileURLToPath(import.meta.url)),'..');
const fixture=mkdtempSync(join(tmpdir(),'elaina-tts-selection-'));
const source=(file)=>JSON.stringify(join(web,'src',file).replaceAll('\\','/'));
const screenshot=process.env.ELAINA_TTS_SELECTION_SCREENSHOT;
// Use the real production stylesheet; fixture roots change Tailwind discovery.
const assets=join(web,'dist/assets');
const css=readFileSync(join(assets,readFileSync(join(web,'dist/index.html'),'utf8').match(/<link[^>]+href="\/assets\/([^"/]+\.css)"/)[1]));
writeFileSync(join(fixture,'index.html'),'<html><head><meta charset="utf-8"><link rel="stylesheet" href="/settings.css"></head><body><div id="root"></div><script type="module" src="/entry.tsx"></script></body></html>');
writeFileSync(join(fixture,'entry.tsx'),`
import React,{useState} from 'react';import{createRoot}from'react-dom/client';
import{SettingsTabGeneral}from ${source('UI/Settings/SettingsTabGeneral.tsx')};
const noOp=()=>{};let activations=[];let stage='mount';const errors=[];window.addEventListener('error',e=>errors.push(e.message));
const routeUpdates=[];let syncs=0;
const catalog={type:'style-bert',provider:'style-bert-vits2-jpextra',runtime:'onnx',models:['Elaina/ready'],unavailable_models:['Elaina/unexported'],supported_languages:['ja'],is_ready:true};
const gpt={type:'gpt-sovits',provider:'gpt-sovits-v2proplus',gpt_weights:['a.ckpt','b.ckpt'],sovits_weights:['a.pth','b.pth'],default_or_recommended_pair:['a.ckpt','a.pth'],supported_languages:['ja'],is_ready:true,missing_folders:[]};
const config={providers:{},reason_primary:{provider:'',model:''},reason_backup:{provider:'',model:''},vision_primary:{provider:'',model:''},asr_primary:{provider:'',model:''},tts_primary:{provider:'style-bert-vits2-jpextra',model:'Elaina/unexported'},companion:{tts_speech_language:'ja',tts_provider_language_preferences:{'gpt-sovits-v2proplus':'en'}}};
const groups=[{provider:'Style-Bert-VITS2-JPEXTRA',models:[{id:'Elaina/ready'}]},{provider:'GPT-SoVITS-V2ProPlus',models:[{id:'a.ckpt | a.pth'}]}];
// An explicit empty choice also exercises the distinct legacy language fallbacks.
const matrix=groups.map(group=>({capability:{id:group.provider,default_language:'ja',normal_ui_languages:['ja','en','']}}));
const props={tab:'models',runtimeConfig:config,registeredProviders:[],registeredCapabilities:[],catalog:{providers:{}},catalogLoading:false,syncingState:{},syncingAll:false,ttsProviderMatrix:matrix,
 onUpdateMemoryBudget:noOp,onUpdateAgentLimit:noOp,onUpdateProvider:noOp,onUpdateCompanion:noOp,onRouteModelOptions:()=>[],onRouteModelGroups:key=>key==='tts_primary'?groups:[{provider:'Cloud',models:[{id:'model-a'}]}],
 onUpdateRoute:(...args)=>routeUpdates.push(args),onAddProvider:noOp,onDeleteProvider:noOp,onRenameProvider:noOp,onSyncProvider:noOp,onSyncAllProviders:()=>syncs++,onCommitManualModel:noOp,catalogEntryFor:()=>undefined,
 getTtsCatalogEntry:provider=>provider.toLowerCase().startsWith('style-bert')?catalog:gpt,onActivateTtsProvider:(...args)=>activations.push(args),ttsActivationState:null,
 voiceRuntimeMode:{status:null,error:null,busy:false,refresh:noOp,save:noOp,restart:noOp},ttsServiceBusy:false,navigationProps:{getEditableConfig:()=>({chapters:[],tabs:{}})}};
const root=createRoot(document.getElementById('root'));
const renderFixture=(patch={})=>{
 Object.assign(props,patch);
 root.render(<main className="elaina-settings" style={{background:'#180f2b',color:'var(--elaina-text-main)',padding:24}}><SettingsTabGeneral {...props}/></main>);
};
renderFixture();
const pause=()=>new Promise(r=>setTimeout(r,30));
const assert=(v,m)=>{if(!v)throw Error(m);};
const wait=async(fn)=>{for(let i=0;i<100;i++){if(fn())return;await pause();}throw Error('condition timeout');};
const selectTrigger=target=>typeof target==='string'?Array.from(document.querySelectorAll('[data-name="'+target+'"],[role="combobox"][aria-label="'+target+'"]')).find(e=>!e.closest('[hidden]'))??null:target;
const optionsOf=async target=>{const t=selectTrigger(target);if(!t||t.disabled)return[];if(t.dataset.state!=='open'){t.click();await pause()}const list=Array.from(document.querySelectorAll('[role="option"]')).map(o=>({value:o.dataset.value,disabled:o.hasAttribute('data-disabled'),text:o.textContent,textContent:o.textContent}));(document.activeElement??document.body).dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));await pause();return list};
const waitOptions=async(target,test,message='option condition timeout')=>{for(let i=0;i<90;i++){if(test(await optionsOf(target)))return;await pause()}throw Error(message+' '+String(test))};
const pick=async(target,value)=>{const t=selectTrigger(target);if(!t)throw Error('missing select '+target);if(t.dataset.state!=='open')t.click();let option;for(let i=0;i<90&&!option;i++){await pause();option=Array.from(document.querySelectorAll('[role="option"]')).find(o=>o.dataset.value===value)}if(!option)throw Error('missing option '+value+' in '+target);option.click();await pause()};
// Weight lists use the Select primitive: the trigger carries data-name and data-value.
const valueOf=name=>selectTrigger(name)?.dataset.value;
const optionOf=async(name,value)=>(await optionsOf(name)).find(o=>o.value===value);
const activate=()=>Array.from(document.querySelectorAll('button')).find(b=>b.textContent==='启动并应用'||b.textContent==='重新验证');
const ttsCard=()=>selectTrigger('tts_primary_model').closest('article');
const activationButton=()=>ttsCard().querySelector('.justify-end > button');
const configureTts=(provider,model)=>renderFixture({
 runtimeConfig:{...config,tts_primary:{provider,model},companion:{...config.companion,tts_speech_language:'en'}},
 ttsActivationState:null,
});
const checkLanguageLayout=()=>{
 const label=selectTrigger('tts_primary_voice_language').closest('label');
 assert(label.className==='col-span-full min-w-0 mt-1 block','language layout classes changed');
 assert(getComputedStyle(label).gridColumn==='1 / -1'&&getComputedStyle(label).marginTop==='4px','language layout changed');
};
(async()=>{
 await wait(()=>selectTrigger('tts_primary_model'));
 checkLanguageLayout();
 assert(ttsCard().querySelector('[aria-label="权重转换"]'),'Style export entry missing');
 assert((await optionsOf('tts_primary_model')).length===2,'engine menu lists exactly the two engines');
 assert(!(await optionsOf('tts_primary_model')).some(o=>o.text.includes('Elaina/')),'weights leaked into category');
 assert((await optionOf('tts_primary_weight',valueOf('tts_primary_weight')))?.disabled,'stale ONNX weight selectable');
 assert(activate().disabled,'stale weight can activate');
 await pick('tts_primary_weight','Elaina/ready');assert(!activate().disabled,'exported weight blocked');activate().click();await pause();
 assert(activations[0][1]==='Elaina/ready','concrete weight not sent');
 assert(config.tts_primary.model==='Elaina/unexported','draft saved before activation');
 stage='switch GPT';await pick('tts_primary_model','GPT-SoVITS-V2ProPlus');await wait(()=>selectTrigger('tts_primary_gpt_weight'));
 checkLanguageLayout();
 assert(!ttsCard().querySelector('[aria-label="权重转换"]'),'Style export entry leaked into GPT');
 assert(valueOf('tts_primary_voice_language')==='en','provider language preference ignored');
 assert(selectTrigger('tts_primary_model').closest('label').parentElement.className==='mb-2.5','GPT engine selector spacing changed');
 assert(!selectTrigger('tts_primary_weight'),'style weight leaked into GPT');
 await pick('tts_primary_gpt_weight','b.ckpt');await pick('tts_primary_sovits_weight','b.pth');activate().click();await pause();
 assert(activations[1][1]==='b.ckpt | b.pth','GPT weights not sent');
 stage='switch Style';await pick('tts_primary_model','Style-Bert-VITS2-JPEXTRA');await wait(()=>selectTrigger('tts_primary_weight'));
 assert(valueOf('tts_primary_weight')==='Elaina/ready','switch used unavailable default');
 assert((await optionOf('tts_primary_weight','Elaina/unexported'))?.disabled,'unexported weight selectable after switch');
 assert(ttsCard().querySelector('[aria-label="权重转换"]'),'Style export entry missing after switch');
 assert(activations[0][2]==='ja'&&activations[1][2]==='en','selected languages not dispatched');

 stage='language fallback differences';
 configureTts('style-bert-vits2-jpextra','Elaina/ready');
 await wait(()=>valueOf('tts_primary_voice_language')==='en'&&valueOf('tts_primary_weight')==='Elaina/ready');
 await pick('tts_primary_voice_language','');
 assert(valueOf('tts_primary_voice_language')==='en','Style display did not fall back to configured language');
 activate().click();await pause();
 assert(activations.at(-1)[2]==='ja','Style activation did not retain its ja fallback');
 await pick('tts_primary_model','GPT-SoVITS-V2ProPlus');
 await wait(()=>selectTrigger('tts_primary_gpt_weight'));
 await pick('tts_primary_voice_language','');
 assert(valueOf('tts_primary_voice_language')==='','GPT empty language was replaced for display');
 activate().click();await pause();
 assert(activations.at(-1)[2]==='','GPT activation changed the supplied language');

 stage='missing GPT weights';
 gpt.missing_folders=['fixture/GPT_weights','fixture/SoVITS_weights'];
 configureTts('gpt-sovits-v2proplus','default');
 await wait(()=>valueOf('tts_primary_gpt_weight')==='default');
 assert(activate().disabled,'default GPT pair can activate');
 assert(ttsCard().textContent.includes('未找到以下权重目录：')&&gpt.missing_folders.every(folder=>ttsCard().textContent.includes(folder)),'missing folders not shown');
 assert(!ttsCard().textContent.includes('没有在这个目录中找到任何支持格式'),'empty-folder hint replaced missing folders');
 gpt.missing_folders=[];gpt.gpt_weights=[];gpt.sovits_weights=[];
 renderFixture();await pause();
 assert(ttsCard().textContent.includes('没有在这个目录中找到任何支持格式的模型文件 (.ckpt, .pth)。'),'empty GPT directory hint missing');
 assert(activate().disabled,'empty GPT directory can activate');
 gpt.gpt_weights=['a.ckpt','b.ckpt'];gpt.sovits_weights=['a.pth','b.pth'];
 configureTts('gpt-sovits-v2proplus','default | a.pth');
 await wait(()=>valueOf('tts_primary_sovits_weight')==='a.pth');
 assert(activate().disabled,'missing GPT weight can activate');
 await pick('tts_primary_gpt_weight','b.ckpt');
 assert(!activate().disabled&&valueOf('tts_primary_sovits_weight')==='a.pth','GPT choice lost the selected SoVITS weight');
 configureTts('gpt-sovits-v2proplus','a.ckpt | default');
 await wait(()=>valueOf('tts_primary_sovits_weight')==='default');
 assert(activate().disabled,'missing SoVITS weight can activate');
 await pick('tts_primary_sovits_weight','b.pth');
 assert(!activate().disabled&&valueOf('tts_primary_gpt_weight')==='a.ckpt','SoVITS choice lost the selected GPT weight');
 configureTts('gpt-sovits-v2proplus','default');
 await wait(()=>valueOf('tts_primary_gpt_weight')==='default');
 await pick('tts_primary_gpt_weight','b.ckpt');
 assert(valueOf('tts_primary_sovits_weight')==='a.pth'&&!activate().disabled,'GPT selection did not fill the default counterpart');
 configureTts('gpt-sovits-v2proplus','default | default');
 await wait(()=>valueOf('tts_primary_sovits_weight')==='default');
 await pick('tts_primary_sovits_weight','b.pth');
 assert(valueOf('tts_primary_gpt_weight')==='a.ckpt'&&!activate().disabled,'SoVITS selection did not fill the default counterpart');

 stage='activation states and ordinary routes';
 for(const [provider,model,weightNames] of [
  ['style-bert-vits2-jpextra','Elaina/ready',['tts_primary_weight']],
  ['gpt-sovits-v2proplus','a.ckpt | a.pth',['tts_primary_gpt_weight','tts_primary_sovits_weight']],
 ]){
  configureTts(provider,model);
  await wait(()=>weightNames.every(name=>selectTrigger(name))&&!activate().disabled);
  renderFixture({ttsActivationState:{target_provider:provider,phase:'loading_model'}});
  await wait(()=>activationButton().textContent==='正在加载模型');
  assert(activationButton().disabled,'busy engine can activate again');
  for(const name of ['tts_primary_model','tts_primary_voice_language',...weightNames]){
   assert(selectTrigger(name).disabled,'busy engine control remains editable: '+name);
  }
  assert(!selectTrigger('reason_primary_model').disabled&&!selectTrigger('vision_primary_model').disabled,'TTS activation locked ordinary routes');
  const reasonCard=selectTrigger('reason_primary_model').closest('article');
  const refresh=Array.from(reasonCard.querySelectorAll('button')).find(button=>button.textContent==='刷新模型');
  assert(refresh&&!refresh.disabled,'ordinary route refresh lost');
  const previousSyncs=syncs;refresh.click();assert(syncs===previousSyncs+1,'ordinary route refresh callback lost');
  assert((await optionOf('reason_primary_model',''))?.disabled,'required reasoning route can be disabled');
  await pick('reason_primary_model',JSON.stringify(['Cloud','model-a']));
  assert(JSON.stringify(routeUpdates.at(-1))===JSON.stringify(['reason_primary',{provider:'Cloud',model:'model-a'}]),'ordinary route update went to TTS draft');
  assert(!(await optionOf('vision_primary_model',''))?.disabled,'optional route cannot be disabled');
  renderFixture({ttsActivationState:{target_provider:provider,phase:'failed',error_message:'fixture activation failure',previous_provider:'previous-fixture'}});
  await wait(()=>activationButton().textContent==='重新验证');
  assert(!activationButton().disabled&&weightNames.every(name=>!selectTrigger(name).disabled),'failed activation did not release controls');
  assert(ttsCard().textContent.includes('启动或验证失败')&&ttsCard().textContent.includes('fixture activation failure')&&ttsCard().textContent.includes('活动引擎仍为 previous-fixture'),'activation failure feedback lost');
 }
 assert(config.tts_primary.model==='Elaina/unexported','extended checks persisted the TTS draft');
 const p=document.createElement('pre');p.id='evidence';p.textContent=JSON.stringify({passed:true,activations,checks:['engine category and nested weights','unexported weights disabled','stale activation prevented','valid weight dispatch','GPT pair selection','draft does not persist before activation','provider language preferences and distinct language fallbacks','missing directories and default GPT weights','activation feedback and independent ordinary routes','export entry and language/engine layout']});document.body.append(p);
})().catch(e=>{const p=document.createElement('pre');p.id='evidence';p.textContent=JSON.stringify({passed:false,error:String(e),stage,errors,body:document.body.innerText.slice(0,350)});document.body.append(p);});
`);
const result = await runDomFixture(fixture, {
  stylesheet: { path: '/settings.css', content: css },
  browserArgs: [
    '--virtual-time-budget=12000',
    '--window-size=1000,1100',
    ...(screenshot ? ['--screenshot=' + screenshot] : []),
  ],
});
console.log(JSON.stringify(result,null,2));
if(!result.passed)throw Error(result.error);
