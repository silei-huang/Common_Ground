import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {flatBattleFixture} from '../support/battle-config.mjs';
const config = JSON.parse(await readFile('server/config/battle.json', 'utf8'));
for (const group of ['arena','wizard','resources','rules','echoes']) {
  assert(config[group] && typeof config[group] === 'object', `missing ${group}`);
  for (const key of Object.keys(config[group])) assert(!Object.hasOwn(config, key), `duplicate ${key}`);
}
const flat = flatBattleFixture(config);
assert.equal(flat.width, 200);
assert.equal(flat.height, 160);
assert.equal(flat.player_max_health, 5755);
assert.equal(flat.player_attack_period, 1.1);
assert.equal(flat.mana_regen_interval, 2.4);
assert.equal(flat.sudden_death_start, 180);
assert.equal(flat.dark_caster_commander.linked_damage_low_level_growth, 1.07);
assert.deepEqual(flat.card_definitions, config.card_definitions);
assert.equal(flat.card_definitions.growing_snowball.levels['18'].damage, 104);
console.log('PASS: canonical grouped defaults, legacy fixture view and exact card tables');
