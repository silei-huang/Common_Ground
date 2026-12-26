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
  drawAreaVisuals(ctx,p,side,[{visual:'ancient_fire_3',center:{x:70,y:80},radius:15,progress:0}]);
  assert(calls.some(c=>c[0]==='ellipse'));assert(calls.some(c=>c[0]==='fillText'&&c[1]==='3'));
  const fx=new VisualEffects();fx.accept([{id:1,tick:60,kind:'ancient_fire_impact',origin:{x:70,y:80},direction:{x:0,y:0},width:40,amount:0}],0,90);calls.length=0;fx.draw(ctx,p,side,500);assert(calls.some(c=>c[0]==='ellipse'));assert.equal(fx.diagnostics().rendered,1);
 }
}
console.log('PASS ancient fire: stage and late fusion impact in both layouts and viewpoints');
