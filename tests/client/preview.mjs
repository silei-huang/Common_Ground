import assert from 'node:assert/strict';
import {placementAllowed,indicatedTarget} from '../../client/src/preview.ts';
import {worldToView,viewToWorld} from '../../client/src/viewpoint.ts';
const occupants=[{position:{x:50,y:80},placement_radius:5},{position:{x:150,y:80},placement_radius:5},{position:{x:80,y:80}}];
assert.equal(placementAllowed({x:59.999,y:80},5,occupants),false);
assert.equal(placementAllowed({x:60,y:80},5,occupants),true);
assert.equal(placementAllowed({x:80,y:80},5,occupants),true);
assert.equal(placementAllowed({x:62,y:80},8,occupants),false);
const afterimage={position:{x:80,y:80},placement_radius:4,visual:'teleport_afterimage'};
assert.equal(placementAllowed({x:80,y:80},5,[afterimage]),false);
assert.equal(placementAllowed({x:89,y:80},5,[afterimage]),true);
for(const player of [1,2]) { const target={x:59,y:80};const view=worldToView(target,200,player);assert.equal(placementAllowed(viewToWorld(view,200,player),5,occupants),false); }
for(const player of [1,2]) {
 const source={x:70,y:40}, target={x:90,y:55};
 assert.deepEqual(indicatedTarget(source,target,false),target);
 const reversed=indicatedTarget(source,target,true);
 assert.deepEqual(reversed,{x:50,y:25});
 assert.deepEqual(indicatedTarget(worldToView(source,200,player),worldToView(target,200,player),true),worldToView(reversed,200,player));
}
console.log('PASS: world-space placement preview, configurable radii, tangency and mirrored views');
