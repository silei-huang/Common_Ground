import assert from 'node:assert/strict';
import {sortCatalog} from '../../client/src/deck-sort.ts';
const entries=[['z',{base_cost:2,quality:'radiant'}],['b',{base_cost:1,quality:'forbidden'}],['a',{base_cost:1,quality:'common'}],['d',{base_cost:3,quality:'rare'}],['e',{base_cost:4,quality:'epic'}],['f',{base_cost:5,quality:'legendary'}]];
const level={z:18,b:9,a:3,d:6,e:12,f:15};const ids=sort=>sortCatalog(entries,sort,id=>level[id]).map(([id])=>id).join('');
assert.equal(ids('cost_asc'),'abzdef');assert.equal(ids('cost_desc'),'fedzab');
assert.equal(ids('level_asc'),'adb efz'.replaceAll(' ',''));assert.equal(ids('level_desc'),'zfebda');
assert.equal(ids('quality_asc'),'adefbz');assert.equal(ids('quality_desc'),'zbfeda');
assert.equal(entries[0][0],'z');console.log('PASS six stable catalog sorts and rarity order');
