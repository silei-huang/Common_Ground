import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {cardDescriptions} from '../../client/src/card-descriptions.js';
import {detailLevelValues} from '../../client/src/card-detail-values.js';
import {legalCardLevels} from '../../client/src/deck-levels.ts';
const defs=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8'))).card_definitions;
const groups={legendary:['spell_copier','biting_cat','randomized_book','random_lightning'],epic:['resource_painter','disarming','explosive_firework','bouncing_aoe','bouncing_dart','spell_copy','card_stealer'],rare:['flying_broomstick','small_shield','healing_drip','hiding_fog','exploding_sand'],common:['circling_birds','speed_increasing_spell','big_shield','area_heal']};
const minima={legendary:9,epic:6,rare:3,common:1};
for(const [quality,kinds] of Object.entries(groups))for(const kind of kinds){assert.equal(defs[kind].quality,quality,kind);assert(!Object.hasOwn(cardDescriptions,kind),kind);const levels=legalCardLevels(defs[kind]);assert(levels.length,kind);assert(levels.every(n=>n>=minima[quality]&&n<=18),kind);}
assert.equal(Object.values(groups).flat().length,20);assert(!Object.hasOwn(cardDescriptions,'empty_mind'));
assert.deepEqual(detailLevelValues('disarming',defs.disarming.parameters,18,null),{damage:300});assert.deepEqual(detailLevelValues('circling_birds',defs.circling_birds.parameters,18,null),{damage:51});assert.deepEqual(detailLevelValues('biting_cat',defs.biting_cat.parameters,18,null),{damage12:317,damage3:475});assert.equal(detailLevelValues('biting_cat',defs.biting_cat.parameters,0,null),null);
console.log('PASS 20 confirmed card rarities, empty descriptions and supported level intersection');
