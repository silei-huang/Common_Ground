import assert from 'node:assert/strict';
import {moveCommand} from '../../client/src/interaction.ts';
const point={x:20,y:35};
assert.deepEqual(moveCommand(point,'ground_click',false),{type:'move',x:20,y:35});
assert.deepEqual(moveCommand(point,'card_drag',false),{type:'move',x:20,y:35});
assert.deepEqual(moveCommand(point,'ground_click',true),{type:'move',source:'ground_click',x:20,y:35});
assert.deepEqual(moveCommand(point,'card_drag',true),{type:'move',source:'card_drag',x:20,y:35});
console.log('PASS move source: legacy server fallback and advertised source');
