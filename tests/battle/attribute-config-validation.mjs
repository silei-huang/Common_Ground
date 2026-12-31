import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp, readFile, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';

const dir = await mkdtemp(join(tmpdir(), 'cg-attribute-config-'));
const defaults = flatBattleFixture(JSON.parse(await readFile('server/config/battle.json', 'utf8')));
try {
  for (const effect of ['virtual', 'not_registered']) {
    const config = structuredClone(defaults);
    config.card_definitions.disarming.effect_id = effect;
    const path = join(dir, `${effect}.json`);
    await writeFile(path, JSON.stringify(config));
    const child = spawn('server/target/debug/common-ground-server', [], {
      env: {...process.env, CG_BATTLE_CONFIG: path, CG_SERVER_PORT: '0'},
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let error = '';
    child.stderr.on('data', chunk => error += chunk);
    const code = await new Promise((resolve, reject) => {
      child.on('error', reject);
      child.on('exit', resolve);
      setTimeout(() => { child.kill(); reject(new Error('invalid configuration unexpectedly started')); }, 5000).unref();
    });
    assert.notEqual(code, 0);
    assert.match(error, /card disarming: unknown effect or missing automatic targeting strategy/);
  }
  console.log('PASS real config loader rejects missing strategy and unknown effect');
} finally {
  await rm(dir, {recursive: true, force: true});
}
