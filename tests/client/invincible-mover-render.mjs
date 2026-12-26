import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {computeLayout} from '../../client/src/layout.ts';
import {CALIBRATION} from '../../client/src/projection.ts';
import {drawAreaVisuals} from '../../client/src/render.ts';
import {VisualEffects} from '../../client/src/visual-effects.ts';
const cfg=JSON.parse(await readFile('client/public/layout.json','utf8'));
for(const [width,height,mode] of [[1280,588,'desktop'],[844,390,'mobile']]){
 const p=computeLayout(width,height,mode,cfg,{width:200,height:160},CALIBRATION).projection;
 for(const side of [1,2]){
  const calls=[];const ctx=new Proxy({}, {get:(o,k)=>k in o?o[k]:(...a)=>calls.push([k,...a]),set:(o,k,v)=>(o[k]=v,true)});
  drawAreaVisuals(ctx,p,side,[{visual:'invincible_mover',center:{x:70,y:80},radius:35,progress:0}]);assert(calls.some(c=>c[0]==='ellipse'));
  calls.length=0;drawAreaVisuals(ctx,p,side,[{visual:'invincible_mover_weak',center:{x:70,y:80},radius:5,progress:.5}]);assert(calls.some(c=>c[0]==='fillText'&&c[1]==='虚弱'));
  const fx=new VisualEffects();fx.accept([{id:1,tick:60,kind:'invincible_mover_impact',origin:{x:70,y:80},direction:{x:0,y:0},width:35,amount:0}],0,90);calls.length=0;fx.draw(ctx,p,side,500);assert(calls.some(c=>c[0]==='ellipse'));assert.equal(fx.diagnostics().rendered,1);
 }
}
console.log('PASS invincible_mover: target and late impact in both layouts and viewpoints');
