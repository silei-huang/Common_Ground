import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {computeLayout} from '../../client/src/layout.ts';
import {CALIBRATION} from '../../client/src/projection.ts';
import {VisualEffects} from '../../client/src/visual-effects.ts';
const cfg=JSON.parse(await readFile('client/public/layout.json','utf8'));
for (const [width,height,mode] of [[1280,588,'desktop'],[844,390,'mobile']]) {
  const p=computeLayout(width,height,mode,cfg,{width:200,height:160},CALIBRATION).projection;
  for (const side of [1,2]) {
    const calls=[];const ctx=new Proxy({}, {get:(o,k)=>k in o?o[k]:(...a)=>calls.push([k,...a]),set:(o,k,v)=>(o[k]=v,true)});
    const fx=new VisualEffects();const event={id:8,tick:60,kind:'dragon_fire_impact',origin:{x:70,y:80},direction:{x:0,y:0},width:25,amount:0};
    fx.accept([event],0,90);fx.accept([event],10,90);fx.draw(ctx,p,side,500);
    assert(calls.some(c=>c[0]==='ellipse'),'late fire impact must be drawn');
    assert.equal(fx.diagnostics().rendered,1,'repeated snapshot must not redraw an event as new');
  }
}
console.log('PASS egg: late fire impact is rendered in both layouts and viewpoints');
