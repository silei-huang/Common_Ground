import assert from 'node:assert/strict';
import {layout,drawArena,drawUnit,drawProjectile,drawMove,drawPreview} from '../../client/src/render.ts';
const calls=[];const ctx=new Proxy({},{get:(o,k)=>k in o?o[k]:(...args)=>calls.push([k,...args]),set:(o,k,v)=>(o[k]=v,true)});
const player={id:1,position:{x:50,y:80},target:{x:80,y:80},facing:0,hit_radius:5,health:60,max_health:100,effects:{block_move:false,block_cast:false,block_attack:false,control_immune:false}};
const snap={width:200,height:160,players:[player],projectiles:[{id:3,position:{x:80,y:80},team:'a',visual:'projectile'}]};
const p=layout(800,500,snap);
drawArena(ctx,p,snap);assert.equal(calls.filter(c=>c[0]==='lineTo').length,4);
calls.length=0;drawUnit(ctx,p,player,true);assert.equal(calls.filter(c=>c[0]==='ellipse').length,1);assert(calls.some(c=>c[0]==='fillRect'));assert(calls.some(c=>c[0]==='fillText'&&c[1].includes('60')&&!c[1].includes('/')));
calls.length=0;drawProjectile(ctx,p,snap.projectiles[0]);assert(calls.some(c=>c[0]==='arc'));drawMove(ctx,p,player.position,player.target);assert(calls.some(c=>c[0]==='setLineDash'));
calls.length=0;drawPreview(ctx,p,player.position,player.target);assert.equal(calls.filter(c=>c[0]==='ellipse').length,1);assert(calls.filter(c=>c[0]==='lineTo').length>=4);
console.log('PASS: arena, analytic unit ellipse, health, projectile and preview drawing');

const {drawHealthBar}=await import('../../client/src/render.ts');const {readFile}=await import('node:fs/promises');const cfg=JSON.parse(await readFile('client/public/layout.json','utf8'));calls.length=0;drawHealthBar(ctx,{x:100,y:100},5127,5755,'self','我',cfg);assert(calls.some(c=>c[0]==='fillText'&&c[1]==='5127'));assert(!calls.some(c=>c[0]==='fillText'&&String(c[1]).includes('/')));assert(calls.some(c=>c[0]==='strokeRect'));const fills=calls.filter(c=>c[0]==='fillRect');assert(Math.abs(fills[1][3]-cfg.healthWidth*5127/5755)<1e-9);assert(calls.some(c=>c[0]==='fillText'&&c[1]==='我'));
calls.length=0;drawProjectile(ctx,p,{id:10,position:{x:60,y:80},team:'a',visual:'storm_cloud'});assert.equal(calls.length,0);
const {drawUnitBody}=await import('../../client/src/render.ts');calls.length=0;drawUnitBody(ctx,p,{...player,height:'air'},true,cfg);assert(calls.some(c=>c[0]==='fillText'&&c[1]==='空'));
calls.length=0;drawUnitBody(ctx,p,{...player,control_immune_carrot_count:3},true,cfg);assert.equal(calls.filter(c=>c[0]==='arc').length,4,'player and three attached markers are drawn');

const {drawHealth}=await import('../../client/src/render.ts');calls.length=0;drawHealth(ctx,p,{...player,effects:{...player.effects,healing_taken_multiplier:0.4}},true,cfg);assert(!calls.some(c=>c[0]==='fillText'&&c[1]==='减疗'));
// Area feedback uses authoritative values and mirrors world positions.
const {drawAreaVisuals,drawAreaFills}=await import('../../client/src/render.ts');
const {drawCompanionVisual}=await import('../../client/src/render.ts');
const domeXs=[];for(const viewer of [1,2]){
 calls.length=0;drawAreaVisuals(ctx,p,viewer,[{center:{x:65,y:80},radius:20,progress:.5,visual:'big_shield',health:555,max_health:1110}]);
 assert(calls.some(c=>c[0]==='ellipse'));calls.length=0;
 drawCompanionVisual(ctx,p,{id:1,name:'big_shield',position:{x:viewer===2?135:65,y:80},team:'a',hit_radius:20,health:555,max_health:1110,facing:0,copying:false,invisible:false,healing_reduced:false},true,cfg);
 assert(calls.some(c=>c[0]==='fillText'&&c[1]==='555'));const bars=calls.filter(c=>c[0]==='fillRect');assert(bars.some(c=>Math.abs(c[3]-cfg.healthWidth/2)<1e-9));domeXs.push(bars[0][1]);
 calls.length=0;drawAreaVisuals(ctx,p,viewer,[{center:{x:65,y:80},radius:5,progress:0,visual:'healing_drip',source:{x:35,y:80}}]);assert(calls.some(c=>c[0]==='lineTo'));
 calls.length=0;drawAreaFills(ctx,p,viewer,[{center:{x:65,y:80},radius:35,progress:0,visual:'mist_area'}]);assert(calls.some(c=>c[0]==='fill'));
}
assert.notEqual(domeXs[0],domeXs[1]);
for(const visual of ['hiding_fog','bouncing_dart','bouncing_aoe','explosive_firework']){calls.length=0;drawProjectile(ctx,p,{id:99,position:{x:80,y:80},team:'a',visual});assert(calls.some(c=>c[0]==='fill'||c[0]==='stroke'),visual);}
console.log('PASS: mirrored dome, healing link, mist and distinct projectile drawing');

for(const team of ['a','b']){drawProjectile(ctx,p,{id:11,position:{x:60,y:80},team,visual:'bird'});assert.equal(ctx.fillStyle,'#ffe781');}
drawProjectile(ctx,p,{id:12,position:{x:60,y:80},team:'a',visual:'normal_attack_striker_attack'});assert.equal(ctx.fillStyle,'#6fcaff');
drawProjectile(ctx,p,{id:13,position:{x:60,y:80},team:'a',visual:'healer_heal'});assert.equal(ctx.fillStyle,'#8fe4ae');
for(const size of [[800,500],[844,390]]){const view=layout(size[0],size[1],snap);calls.length=0;drawProjectile(ctx,view,{id:88,position:{x:80,y:80},team:'a',visual:'charged_truck'});assert(calls.some(c=>c[0]==='fillRect'));assert(calls.some(c=>c[0]==='strokeRect'));}
console.log('PASS storm car visual at desktop and simulated mobile sizes');
for(const viewer of [1,2]){calls.length=0;drawAreaVisuals(ctx,p,viewer,[{center:{x:65,y:80},radius:7,progress:0,visual:'storm_dot'}]);assert(calls.some(c=>c[0]==='ellipse'));}
console.log('PASS storm damage marker in both viewpoints');
for(const viewer of [1,2]){calls.length=0;drawAreaVisuals(ctx,p,viewer,[{center:{x:40,y:80},source:{x:190,y:80},radius:20,progress:.2,visual:'blowing_wind'}]);assert(calls.some(c=>c[0]==='clip'));assert(calls.filter(c=>c[0]==='lineTo').length>=6);}
console.log('PASS blowing_wind area clips and renders from both viewpoints');
for(const viewer of [1,2]){calls.length=0;drawAreaVisuals(ctx,p,viewer,[{center:{x:40,y:80},source:{x:240,y:80},radius:11.5,progress:.2,visual:'multi_ice'}]);assert(calls.some(c=>c[0]==='clip'));assert(calls.filter(c=>c[0]==='lineTo').length>=6);calls.length=0;drawProjectile(ctx,p,{id:89,position:{x:80,y:80},team:'a',visual:'multi_ice_marker'});assert(calls.filter(c=>c[0]==='lineTo').length>=2);}
console.log('PASS multi ice tracks and markers in both viewpoints');
calls.length=0;drawProjectile(ctx,p,{id:90,position:{x:80,y:80},team:'a',visual:'multi_ice_snowman'});assert(calls.filter(c=>c[0]==='arc').length===2);assert(calls.some(c=>c[0]==='fill'));console.log('PASS temporary multi ice snowman visual');
calls.length=0;drawProjectile(ctx,p,{id:91,position:{x:80,y:80},team:'a',visual:'snowball_snowman'});assert.equal(calls.filter(c=>c[0]==='arc').length,2);console.log('PASS snowball snowman visual remains distinct from multi ice markers');
for(const size of [[800,500],[844,390]]){const view=layout(size[0],size[1],snap);calls.length=0;drawProjectile(ctx,view,{id:92,position:{x:80,y:80},team:'a',visual:'gift_box_throw'});assert(calls.some(c=>c[0]==='fillRect'));assert(calls.some(c=>c[0]==='strokeRect'));}
for(const size of [[800,500],[844,390]]){const view=layout(size[0],size[1],snap);calls.length=0;drawProjectile(ctx,view,{id:93,position:{x:80,y:80},team:'a',visual:'damage_increaser_bolt'});assert(calls.some(c=>c[0]==='arc'));assert(calls.some(c=>c[0]==='fill'));}
for(const viewer of [1,2]){calls.length=0;drawAreaVisuals(ctx,p,viewer,[{center:{x:40,y:80},source:{x:65,y:80},radius:80,progress:.5,visual:'bond_strengthener_link'}]);assert(calls.filter(c=>c[0]==='lineTo').length>=13);assert(calls.filter(c=>c[0]==='stroke').length>=2);}
