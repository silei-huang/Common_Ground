import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {VisualEffects} from '../../client/src/visual-effects.ts';
import {computeLayout} from '../../client/src/layout.ts';
import {CALIBRATION} from '../../client/src/projection.ts';
const cfg=JSON.parse(await readFile('client/public/layout.json','utf8'));
for(const [width,height,mode] of [[1280,720,'desktop'],[844,390,'mobile']]) for(const player of [1,2]){
 const p=computeLayout(width,height,mode,cfg,{width:200,height:160},CALIBRATION).projection;
 const calls=[],ctx=new Proxy({},{get:(o,k)=>k in o?o[k]:(...a)=>calls.push([k,...a]),set:(o,k,v)=>(o[k]=v,true)});
 const fx=new VisualEffects(),event={id:1,tick:60,kind:'animal_eater_vanish',origin:{x:30,y:80},direction:{x:0,y:0},width:5,amount:0};
 fx.accept([event,event],0,60);fx.draw(ctx,p,player,10);
 assert(calls.some(x=>x[0]==='stroke'));assert.equal(fx.diagnostics().rendered,1);
}
console.log('PASS: animal_eater vanish event renders once in both viewpoints and layouts');
