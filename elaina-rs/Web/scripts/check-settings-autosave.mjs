import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";
const root = fileURLToPath(new URL("..", import.meta.url));
const require = createRequire(import.meta.url);
function loader(overrides = {}) {
  const cache = new Map();
  function load(path) {
    path = resolve(path);
    if (!existsSync(path)) path += existsSync(`${path}.ts`) ? ".ts" : ".tsx";
    if (cache.has(path)) return cache.get(path).exports;
    const module = { exports: {} };
    cache.set(path, module);
    const output = ts.transpileModule(readFileSync(path, "utf8"), {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020, jsx: ts.JsxEmit.ReactJSX, esModuleInterop: true },
    }).outputText;
    new Function("require", "module", "exports", output)((id) => {
      if (id in overrides) return overrides[id];
      return id.startsWith(".") ? load(resolve(dirname(path), id)) : require(id);
    }, module, module.exports);
    return module.exports;
  }
  return (path) => load(resolve(root, path));
}


const { SettingsAutosave } = loader()("src/Service/settings/settingsAutosave.ts");
const delay = ms => new Promise(r => setTimeout(r, ms));
const deferred = () => { let resolve; const promise = new Promise(r => resolve = r); return { promise, resolve }; };
let saved = {
 reason_primary:{provider:'Main',model:'one'}, reason_backup:{provider:'',model:''}, vision_primary:{provider:'',model:''}, asr_primary:{provider:'',model:''}, tts_primary:{provider:'',model:''},
 providers:{Main:{base_url:'https://example.invalid/v1',api_key:'fixture',timeout_seconds:30,max_tokens:2048,temperature:0.7}},
 companion:{skin:'A',dialogue:{expansionBias:'balanced',speechLookahead:2},roast:{intervalMinutes:5}},
 traveler:{name:'initial'},stardust:{maxBeats:4,speechLookahead:2,worldBookMaxEntries:6,worldBookMaxChars:1800,styleExampleMax:2},
 memory:{contextWindowTokens:8192,reservedOutputTokens:1200,systemPromptTokens:1200,minDialogueTokens:500,factsRatio:0.15,loreRatio:0.25,relevantHistoryRatio:0.3,maxLoreChars:3500,maxLoreEntries:16},
};
let draft=structuredClone(saved),writes=0,fail=false,hold=null,concurrent=0,maxConcurrent=0;
const statuses=[];
const writer=new SettingsAutosave({read:async()=>structuredClone(saved),write:async config=>{
 concurrent++;maxConcurrent=Math.max(maxConcurrent,concurrent);
 try{if(hold)await hold.promise;if(fail)throw Error('fixture outage');writes++;saved=structuredClone(config);}finally{concurrent--;}
},status:s=>statuses.push(s)},15);
writer.observe(draft);await delay(25);assert.equal(writes,0,'hydration wrote config');
draft={...draft,traveler:{name:'a'}};writer.observe(draft);
draft={...draft,traveler:{name:'ab'}};writer.observe(draft);
draft={...draft,traveler:{name:'abc'}};writer.observe(draft);
saved.companion.external='keep';saved.stardust.maxBeats=7;
await delay(35);assert.equal(writes,1);assert.equal(saved.traveler.name,'abc');assert.equal(saved.companion.external,'keep');assert.equal(saved.stardust.maxBeats,7);
hold=deferred();draft={...draft,traveler:{name:'first'}};writer.observe(draft,false);const flight=writer.flush();await delay(1);
draft={...draft,traveler:{name:'latest'}};writer.observe(draft,false);hold.resolve();hold=null;assert.equal(await flight,true);assert.equal(saved.traveler.name,'latest');assert.equal(maxConcurrent,1);
fail=true;draft={...draft,traveler:{name:'retry'}};writer.observe(draft,false);assert.equal(await writer.flush(),false);assert.equal(saved.traveler.name,'latest');assert.equal(statuses.at(-1).phase,'error');
fail=false;assert.equal(await writer.flush(),true);assert.equal(saved.traveler.name,'retry');
const valid=structuredClone(draft),count=writes;draft.providers.Main.max_tokens=NaN;writer.observe(draft);await delay(25);assert.equal(writes,count);assert.equal(await writer.flush(),false);assert.equal(statuses.at(-1).phase,'invalid');
draft=structuredClone(valid);draft.memory.requestContextWindowTokens=1000;writer.observe(draft);assert.equal(await writer.flush(),false);assert.equal(writes,count);
draft=structuredClone(valid);delete draft.providers.Main;saved.providers.External={...valid.providers.Main};writer.observe(draft,false);assert.equal(await writer.flush(),true);assert(!saved.providers.Main);assert(saved.providers.External,'external provider was lost');
draft.traveler.name='close flush';writer.observe(draft);assert.equal(await writer.flush(),true);assert.equal(saved.traveler.name,'close flush');
writer.cancelTimer();console.log(JSON.stringify({passed:true,writes,maxConcurrent,checks:['hydration','debounce','external changes and Stardust ownership','edits during save','failure and retry','invalid and cap drafts','provider deletion','close flush']}));

// The removed footer Save also owned skin commits. Selections must now persist
// serially and expose failures to the close coordinator.
const skinCalls=[];let skinConfig={companion:{skin:'original'}},skinFailure=false;
const { useAppearanceSettings } = loader({
 react:{useState:v=>[typeof v==='function'?v():v,()=>{}],useRef:v=>({current:v}),useEffect:()=>{},useCallback:fn=>fn},
 '../commandBus':{commandBus:{setSkin:async path=>{await delay(5);if(skinFailure)throw Error('fixture');skinCalls.push(path);}}},
})("src/Service/settings/appearanceSettings.ts");
const appearance=useAppearanceSettings({selectedSkinPath:'',runtimeConfig:null,setCharacterState:()=>{},setRuntimeConfig:update=>skinConfig=update(skinConfig),setCurrentSkinPath:()=>{},setSelectedSkinPath:()=>{},setSkins:()=>{},setMascotMood:()=>{},showSystemNotice:()=>{}});
void appearance.previewSkin('A');void appearance.previewSkin('B');assert.equal(await appearance.flushWardrobeChanges(),true);assert.deepEqual(skinCalls,['A','B']);assert.equal(skinConfig.companion.skin,'B');
skinFailure=true;await appearance.previewSkin('C');assert.equal(await appearance.flushWardrobeChanges(),false);assert.equal(skinConfig.companion.skin,'B');
console.log('Skin automatic commit ordering and close-time failure checks passed.');
