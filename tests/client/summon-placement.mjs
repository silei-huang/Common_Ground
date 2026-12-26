import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {showFallbackCastPreview,showSummonAimPoint,summonPlacementPreview} from '../../client/src/summon-preview.ts';
import {placementRangePolygon} from '../../client/src/preview.ts';
import {worldToView,viewToWorld} from '../../client/src/viewpoint.ts';
const config=JSON.parse(await readFile('server/config/battle.json','utf8'));
const near=(a,b)=>assert(Math.abs(a-b)<1e-8,`${a} != ${b}`);
function preview(kind,origin,target,extra={}){
 const definition=config.card_definitions[kind];
 return summonPlacementPreview({card:{kind,id:1,level:18,cost:0},definition,detail:{parameters:definition.parameters??{},levels:definition.levels??{}},origin,target,facing:0,team:'a',width:200,height:160,sourceRadius:5,overrides:config.duo.card_level_overrides,...extra});
}
for(const [kind,radius,range] of [['resource_painter',5,60],['spell_copier',5,30],['troll',10,30],['splitting_cat',6,50],['self_protecting_crab',8,60]]){
 const inside=preview(kind,{x:50,y:80},{x:60,y:80}); near(inside.footprints[0].radius,radius);near(inside.target.x,60);near(inside.footprints[0].center.x,60);
 const outside=preview(kind,{x:50,y:80},{x:190,y:80});near(outside.target.x,50+range);near(outside.footprints[0].center.x,50+range);
}
for(const [side,origin,team] of [[1,{x:80,y:80},'a'],[2,{x:120,y:80},'b']]){
 const goal=side===1?{x:190,y:150}:{x:10,y:150};
 const p=preview('three_fighters',origin,goal,{team});assert(side===1?p.target.x<=100:p.target.x>=100);assert.equal(p.footprints.length,3);assert.deepEqual(p.footprints.map(x=>x.radius),[5,8,8]);
 const a=viewToWorld(worldToView(p.target,200,side),200,side);near(a.x,p.target.x);near(a.y,p.target.y);
 const poly=placementRangePolygon(origin,60,p.minX,p.maxX,160);assert(poly.length>0);for(const pt of poly){assert(pt.x>=p.minX-1e-8&&pt.x<=p.maxX+1e-8&&pt.y>=-1e-8&&pt.y<=160+1e-8);assert(Math.hypot(pt.x-origin.x,pt.y-origin.y)<=60+1e-8);}
}
const edge=preview('troll',{x:195,y:155},{x:250,y:200},{team:'b'});assert(edge.target.x<=200&&edge.target.y<=160);assert(Math.hypot(edge.target.x-195,edge.target.y-155)<=30+1e-8);
for(const [kind,count] of [['biting_flies',3],['six_spiders',6],['self_protecting_statue',2],['twin_fighters',2],['one_book',1],['three_books',3]]){
 const p=preview(kind,{x:40,y:80},{x:80,y:80});assert.equal(p.footprints.length,count,kind);if(kind.startsWith('monster_book'))assert(p.footprints.every(f=>f.center.x===40&&f.center.y===80));
}
const turner=preview('player_clone',{x:40,y:80},{x:190,y:80},{sourceRadius:7});near(turner.target.x,180);near(turner.footprints[0].radius,7);
const robin=preview('ball_striker',{x:40,y:80},{x:130,y:80});near(robin.footprints[0].center.x,50);
for(const [kind,def] of Object.entries(config.card_definitions))if(['summon','companion'].includes(def.category)){
 const p=preview(kind,{x:50,y:80},{x:80,y:80});assert(p,kind);if(!['animal_eater','control_immune_carrot'].includes(def.effect_id))assert(p.footprints.length>0,`missing footprint for ${kind}`);
}
console.log('PASS summon placement: configuration, radii, clipped ranges, formations, mirrored views and all current summon definitions');
const animal_eater=preview('animal_eater',{x:50,y:80},{x:140,y:80},{hostileTarget:{x:120,y:80}});
near(animal_eater.footprints[0].center.x,64);near(animal_eater.footprints[0].radius,5);
assert.equal(preview('animal_eater',{x:50,y:80},{x:140,y:80}).footprints.length,0,'unknown target must not invent a spawn position');
assert.equal(showSummonAimPoint(preview('animal_eater',{x:50,y:80},{x:140,y:80}),{x:140,y:80}),false,'unknown target must not draw a misleading point at the requested location');
assert.equal(showSummonAimPoint(robin,robin.target),true,'a known spawn offset retains the requested aim point');
assert.equal(showFallbackCastPreview(null,'point',true),false,'missing server geometry must not produce a false placement');
assert.equal(showFallbackCastPreview(null,'point',false),true,'ordinary spell previews remain visible');
const moved=preview('resource_painter',{x:80,y:80},{x:190,y:80});near(moved.target.x,140);
const duo=preview('troll',{x:210,y:50},{x:0,y:60},{team:'b',mode:'duo',width:250,height:180});assert(Math.hypot(duo.target.x-210,duo.target.y-50)<=30+1e-8);
const synthetic={category:'summon',effect_id:'troll',max_cast_distance:33,current_half_only:false};
const dynamic=summonPlacementPreview({card:{kind:'spell_copy',effect_kind:'troll',effect_level:19,level:18,id:5,cost:1},definition:synthetic,detail:{parameters:{radius:4},levels:{18:{radius:6},19:{radius:9}}},origin:{x:50,y:80},target:{x:150,y:80},facing:0,team:'a',width:200,height:160,mode:'duo',sourceRadius:5,overrides:{troll:{19:{radius:11}}}});
near(dynamic.target.x,83);near(dynamic.footprints[0].radius,11);
for(const [team,origin,target,side] of [['a',{x:40,y:50},{x:240,y:175},1],['b',{x:210,y:130},{x:10,y:5},2]]){
 const p=preview('three_fighters',origin,target,{team,mode:'duo',width:250,height:180});
 assert.equal(p.footprints.length,3);assert(team==='a'?p.target.x<=125:p.target.x>=125);
 const viewed=worldToView(p.target,250,side),roundtrip=viewToWorld(viewed,250,side);near(roundtrip.x,p.target.x);near(roundtrip.y,p.target.y);
 const border=placementRangePolygon(origin,p.range,p.minX,p.maxX,180);assert(border.every(q=>q.x>=p.minX-1e-9&&q.x<=p.maxX+1e-9&&q.y>=-1e-9&&q.y<=180+1e-9));
}
