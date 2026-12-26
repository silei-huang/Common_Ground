import assert from 'node:assert/strict';
import {selfTargetIntent} from '../../client/src/self-target.ts';
import {makeProjection,toScreen} from '../../client/src/projection.ts';
import {worldToView} from '../../client/src/viewpoint.ts';
const projection=makeProjection(200,160,900,400),card={friendly_target_range:90};
const snapshot={width:200,players:[{id:1,position:{x:30,y:80},hit_radius:5,health:50},{id:2,position:{x:170,y:80},hit_radius:5,health:50}],units:[]};
for(const id of [1,2]) {
 const own=snapshot.players[id-1].position,point=toScreen(worldToView(own,200,id),projection);
 assert(selfTargetIntent(snapshot,card,id,own,point,projection,3));
 assert(!selfTargetIntent(snapshot,undefined,id,own,point,projection,3));
 assert(!selfTargetIntent(snapshot,card,id,{x:100,y:80},{x:0,y:0},projection,3));
 const friend={team:id===1?'a':'b',health:100,position:{x:own.x+3,y:80},hit_radius:5};
 assert(!selfTargetIntent({...snapshot,units:[friend]},card,id,friend.position,toScreen(worldToView(friend.position,200,id),projection),projection,3));
}
console.log('PASS self-target intent, mirror, off-target and closer ally');
const duo={width:200,players:[{id:3,team:'a',position:{x:30,y:50},hit_radius:5,health:50},{id:4,team:'b',position:{x:170,y:80},hit_radius:5,health:50},{id:2,team:'b',position:{x:165,y:80},hit_radius:5,health:50}],units:[]};
const me=duo.players[1].position,screen=toScreen(worldToView(me,200,2),projection);
assert(selfTargetIntent(duo,card,4,me,screen,projection,3),'B side uses team-based mirror');
const ally=duo.players[2].position;
assert(!selfTargetIntent(duo,card,4,ally,toScreen(worldToView(ally,200,2),projection),projection,3),'allied player can be targeted instead of self');
console.log('PASS duo team mirror and allied player targeting');
const searchCard={...card,preview_type:'circle',preview_radius:15};
const ownPoint=snapshot.players[0].position,aim={x:34,y:80},smallAlly={team:'a',health:100,position:{x:37.5,y:80},hit_radius:.1};
assert(!selfTargetIntent({...snapshot,units:[smallAlly]},searchCard,1,aim,toScreen(ownPoint,projection),projection,3),'nearest ally in search circle must win');
assert(selfTargetIntent({...snapshot,units:[{...smallAlly,heal_target:false}]},searchCard,1,aim,toScreen(ownPoint,projection),projection,3),'non-healable structures are not friendly healing targets');
