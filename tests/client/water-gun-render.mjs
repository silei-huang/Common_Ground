import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {computeLayout} from '../../client/src/layout.ts';
import {CALIBRATION} from '../../client/src/projection.ts';
import {drawAreaVisuals} from '../../client/src/render.ts';
import {VisualEffects} from '../../client/src/visual-effects.ts';
const cfg=JSON.parse(await readFile('client/public/layout.json','utf8'));
for(const [width,height,mode] of [[1280,588,'desktop'],[844,390,'mobile']]) {
 const p=computeLayout(width,height,mode,cfg,{width:200,height:160},CALIBRATION).projection;
 const calls=[];const ctx=new Proxy({}, {get:(o,k)=>k in o?o[k]:(...a)=>calls.push([k,...a]),set:(o,k,v)=>(o[k]=v,true)});
 for(const side of [1,2]) {
  calls.length=0;drawAreaVisuals(ctx,p,side,[{visual:'water_channel',center:{x:40,y:80},source:{x:200,y:80},radius:12,progress:.5}]);
  assert(calls.some(c=>c[0]==='clip'));assert(calls.filter(c=>c[0]==='lineTo').length>=4);
  const fx=new VisualEffects(), event={id:7,tick:60,kind:'water_impact',origin:{x:100,y:80},direction:{x:0,y:0},width:15,amount:0};
  fx.accept([event],0,90);fx.accept([event],10,90);calls.length=0;fx.draw(ctx,p,side,500);
  assert(calls.some(c=>c[0]==='ellipse'),'late snapshot impact must draw on first frame');
  assert.equal(fx.diagnostics().rendered,1,'duplicate snapshot must not duplicate impact');
 }
}
console.log('PASS water_gun: channel and late impact drawing in both layouts and viewpoints');
