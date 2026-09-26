import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import ts from 'typescript';
const code=readFileSync(new URL('../src/components/MascotCanvas/CanvasBudget.ts',import.meta.url),'utf8');
const compiled=ts.transpileModule(code,{compilerOptions:{module:ts.ModuleKind.ES2022}}).outputText;
const {canvasBackingSize:size,MAX_BACKING_PIXELS:budget}=await import('data:text/javascript;base64,'+Buffer.from(compiled).toString('base64'));
assert.deepEqual(size(330,500,3,1),{width:330,height:500});
assert.deepEqual(size(330,500,3,1.5),{width:495,height:750});
assert.deepEqual(size(330,500,2,3),{width:660,height:1000});
for(const width of [0,330,990,10000,1e300,NaN]) for(const height of [0,500,1500,10000,Infinity]) {
 const actual=size(width,height,3,3);
 assert(Number.isInteger(actual.width)&&Number.isInteger(actual.height));
 assert(actual.width>=1&&actual.height>=1&&actual.width<=4096&&actual.height<=4096);
 assert(actual.width*actual.height<=budget);
}
const zoom=size(990,1500,3,3);assert(Math.abs(zoom.width/zoom.height-990/1500)<.002);
console.log('Mascot backing budget passed: physical density, quality ceiling, zoom/aspect, pathological sizes.');
