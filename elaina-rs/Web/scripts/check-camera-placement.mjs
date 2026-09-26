import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import ts from 'typescript';
const code=readFileSync(new URL('../src/UI/cameraPlacement.ts',import.meta.url),'utf8');
const compiled=ts.transpileModule(code,{compilerOptions:{module:ts.ModuleKind.ES2022,target:ts.ScriptTarget.ES2022}}).outputText;
const {placeCameraPreview:place}=await import('data:text/javascript;base64,'+Buffer.from(compiled).toString('base64'));
const overlaps=(a,b)=>a.left<b.left+b.width&&a.left+a.width>b.left&&a.top<b.top+b.height&&a.top+a.height>b.top;
for(const [areas,anchor] of [
 [[{left:0,top:0,width:850,height:650}],{left:480,top:580,width:340,height:64}],
 [[{left:0,top:0,width:480,height:360}],{left:120,top:180,width:340,height:64}],
 [[{left:0,top:0,width:480,height:360}],{left:120,top:10,width:340,height:64}],
 [[{left:0,top:0,width:1280,height:720},{left:1500,top:200,width:1280,height:680}],{left:2400,top:800,width:340,height:64}],
 [[{left:0,top:0,width:850,height:650}],{left:3000,top:-500,width:340,height:64}],
]) for(const ratio of [4/3,16/9,9/16]) {
 const p=place(anchor,areas,ratio);
 assert(areas.some(a=>p.left>=a.left&&p.top>=a.top&&p.left+p.width<=a.left+a.width&&p.top+p.height<=a.top+a.height));
 assert(p.width>0&&p.height>=110);
 assert(!overlaps(p,anchor),'preview must avoid toolbar when space exists');
}
console.log('Camera placement passed: work areas/gaps, edge/offscreen anchors, portrait/landscape and small viewport.');
