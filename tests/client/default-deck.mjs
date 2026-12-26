import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
const config=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
assert.deepEqual(config.test_deck,['disarming','spell_copy','exploding_sand','speed_increasing_spell','circling_birds','biting_cat','random_lightning','flying_broomstick']);
assert.equal(config.test_companions[0],'spell_copier');
for(const kind of ['hiding_fog','area_heal','explosive_firework','healing_drip','small_shield','randomized_book','card_stealer','bouncing_dart','bouncing_aoe','big_shield'])assert(config.card_definitions[kind],`${kind} must remain registered`);
console.log('PASS fixed eight-card baseline and independent registered card pool');
