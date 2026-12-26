import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {computeLayout} from '../../client/src/layout.ts';
import {CALIBRATION} from '../../client/src/projection.ts';
import {drawAreaVisuals,drawUnitBody} from '../../client/src/render.ts';
import {VisualEffects} from '../../client/src/visual-effects.ts';
const cfg=JSON.parse(await readFile('client/public/layout.json','utf8'));
for(const [mode,w,h] of [['desktop',1067,800],['mobile',1280,588]]){
 const calls=[];const ctx=new Proxy({},{get:(o,k)=>k in o?o[k]:(...args)=>calls.push([k,...args]),set:(o,k,v)=>(o[k]=v,true)});
 const p=computeLayout(w,h,mode,cfg,{width:200,height:160},CALIBRATION).projection;
 for(const player of [1,2]){
  calls.length=0;drawAreaVisuals(ctx,p,player,[{center:{x:140,y:80},radius:28,progress:.5,visual:'exploding_sand'}]);assert(calls.some(c=>c[0]==='ellipse'));
  calls.length=0;const effects=new VisualEffects();effects.accept([{id:1,kind:'sand_impact',origin:{x:140,y:80},direction:{x:0,y:0},width:28,tick:1,amount:0}],0);effects.draw(ctx,p,player,0);assert(calls.some(c=>c[0]==='arc'));assert.equal(effects.diagnostics().rendered,1);effects.draw(ctx,p,player,250);assert.equal(effects.diagnostics().pending,0);
  calls.length=0;const gift=new VisualEffects();gift.accept([{id:2,kind:'gift_box_impact',origin:{x:140,y:80},direction:{x:0,y:0},width:20,tick:1,amount:0}],0);gift.draw(ctx,p,player,0);assert(calls.some(c=>c[0]==='arc'));assert.equal(gift.diagnostics().rendered,1);
 }
 const u={id:1,position:{x:60,y:80},target:{x:60,y:80},facing:0,hit_radius:5,health:100,max_health:100,effects:{block_move:false,block_cast:false,block_attack:false,control_immune:false}};
 calls.length=0;drawUnitBody(ctx,p,u,true,cfg);const ground=calls.find(c=>c[0]==='arc')[2];calls.length=0;drawUnitBody(ctx,p,{...u,lift_progress:.5},true,cfg);const lifted=calls.find(c=>c[0]==='arc')[2];assert(lifted<ground);
}
console.log('PASS: mirrored exploding_sand warning and impact plus lifted unit body at desktop/mobile sizes');
