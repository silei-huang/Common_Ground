import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {computeLayout} from '../../client/src/layout.ts';
import {CALIBRATION} from '../../client/src/projection.ts';
import {worldToView} from '../../client/src/viewpoint.ts';
import {drawProjectile} from '../../client/src/render.ts';
const cfg=JSON.parse(await readFile('client/public/layout.json','utf8'));
for(const [width,height,mode] of [[1280,720,'desktop'],[844,390,'mobile']]) for(const player of [1,2]){
 const p=computeLayout(width,height,mode,cfg,{width:200,height:160},CALIBRATION).projection;
 const calls=[],ctx=new Proxy({},{get:(o,k)=>k in o?o[k]:(...a)=>calls.push([k,...a]),set:(o,k,v)=>(o[k]=v,true)});
 drawProjectile(ctx,p,{id:1,team:'a',visual:'teleport_afterimage',position:worldToView({x:50,y:80},200,player)},cfg);
 assert(calls.some(x=>x[0]==='arc'));assert(calls.some(x=>x[0]==='stroke'));
}
console.log('PASS: healthless afterimage draws for both viewpoints and layouts');
