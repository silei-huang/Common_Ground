import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {drawAreaVisuals,drawProjectile} from '../../client/src/render.ts';
import {computeLayout} from '../../client/src/layout.ts';
import {CALIBRATION} from '../../client/src/projection.ts';
const cfg=JSON.parse(await readFile('client/public/layout.json','utf8'));
for(const [width,height,mode] of [[1280,720,'desktop'],[844,390,'mobile']]) for(const player of [1,2]) {
 const projection=computeLayout(width,height,mode,cfg,{width:200,height:160},CALIBRATION).projection;
 const calls=[],ctx=new Proxy({},{get:(o,k)=>k in o?o[k]:(...args)=>calls.push([k,...args]),set:(o,k,v)=>(o[k]=v,true)});
 drawAreaVisuals(ctx,projection,player,[{center:{x:40,y:80},radius:25,progress:.5,visual:'card_order_strengthener_mana'}]);
 assert(calls.some(c=>c[0]==='stroke'),'mana circle must be drawn');
 calls.length=0;
 // The render loop supplies the mirrored projectile coordinate for player 2.
 drawProjectile(ctx,projection,{id:1,position:{x:player===2?160:40,y:80},team:'a',visual:'card_order_strengthener_note'},cfg);
 assert(calls.some(c=>c[0]==='fill')&&calls.some(c=>c[0]==='stroke'),'note icon must be drawn');
 calls.length=0;
 drawProjectile(ctx,projection,{id:2,position:{x:player===2?160:40,y:80},team:'a',visual:'broom_shadow'},cfg);
 assert(calls.some(c=>c[0]==='stroke'),'independent broom path must be drawn');
}
console.log('PASS: CardOrderStrengthener mana circle and note in both layouts and views');
