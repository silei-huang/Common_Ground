import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {drawAreaVisuals} from '../../client/src/render.ts';
import {computeLayout} from '../../client/src/layout.ts';
import {CALIBRATION} from '../../client/src/projection.ts';
const cfg=JSON.parse(await readFile('client/public/layout.json','utf8'));
for(const [width,height,mode] of [[1280,720,'desktop'],[844,390,'mobile']]) for(const player of [1,2]) for(const count of [0,4,6]){
 const p=computeLayout(width,height,mode,cfg,{width:200,height:160},CALIBRATION).projection;
 const calls=[],ctx=new Proxy({},{get:(o,k)=>k in o?o[k]:(...a)=>calls.push([k,...a]),set:(o,k,v)=>(o[k]=v,true)});
 drawAreaVisuals(ctx,p,player,[{center:{x:40,y:80},radius:8,progress:.5,visual:'flock_orbit',health:count}]);
 assert.equal(calls.filter(c=>c[0]==='arc').length,count);
}
console.log('PASS: protective_bird orbit draws authoritative remaining count in both views and layouts');
