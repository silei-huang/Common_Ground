import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {mkdtemp, readFile, writeFile, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {createHash} from 'node:crypto';
import {createServer} from '../../client/node_modules/vite/dist/node/index.js';

const dir = await mkdtemp(join(tmpdir(), 'cg-grouped-config-'));
let vite;
try {
  const config = flatBattleFixture(JSON.parse(await readFile('server/config/battle.json', 'utf8')));
  config.wizard = {player_max_health: 6123, player_attack_damage: 64};
  delete config.player_max_health;
  delete config.player_attack_damage;
  const raw = Buffer.from(JSON.stringify(config));
  const path = join(dir, 'battle.json');
  await writeFile(path, raw);
  process.env.CG_BATTLE_CONFIG = path;
  vite = await createServer({configFile: resolve('client/vite.config.js'), root: resolve('client'), server: {middlewareMode: true}});
  const definitions = await vite.ssrLoadModule('virtual:cg-card-definitions');
  assert.deepEqual(definitions.bookStats, {health: 6123, attack: 64});
  assert.equal(definitions.configHash, createHash('sha256').update(raw).digest('hex'));
  assert(definitions.definitions.disarming);
  console.log('PASS: grouped wizard configuration supplies client stats and exact raw-file hash');
} finally {
  await vite?.close();
  await rm(dir, {recursive: true, force: true});
}
