import assert from 'node:assert/strict';import {legalCardLevels} from '../../client/src/deck-levels.ts';
for(const [quality,min] of [['common',1],['rare',3],['epic',6],['legendary',9],['radiant',9],['abyss',9]]){const levels=legalCardLevels({quality});assert.equal(levels[0],min);assert.equal(levels.at(-1),18);}
assert.deepEqual(legalCardLevels({quality:'epic',levels:{'5':{},'6':{},'18':{},'19':{}}}),[6,18]);assert.deepEqual(legalCardLevels({levels:{'19':{}}}),[]);console.log('PASS rarity limits and configured level intersection');
