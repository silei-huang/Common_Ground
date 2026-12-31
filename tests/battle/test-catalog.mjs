import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtemp, readFile, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import net from 'node:net';
import { setTimeout as delay } from 'node:timers/promises';
import { testCardDefinitions } from '../../client/test-card-definitions.js';

const dir = await mkdtemp(join(tmpdir(), 'cg-catalog-'));
const config = flatBattleFixture(JSON.parse(await readFile('server/config/battle.json', 'utf8')));
const definitions = testCardDefinitions(config);
const cards = ['test_instant', 'test_stop', 'test_keep', 'disarming', 'spell_copy', 'circling_birds', 'biting_cat', 'speed_increasing_spell'];
const loadout = { cards: cards.map(kind => ({ kind, level: 18 })), companions: [{ kind: 'ball_striker', level: 18 }], echo: null };
const loadouts = join(dir, 'loadouts.json');
await writeFile(loadouts, JSON.stringify([loadout, loadout]));
const observed = new Set();
try {
  for (let seed = 0; seed < 12 && observed.size < Object.keys(definitions).length; seed++) {
    config.battle_seed = seed;
    const configFile = join(dir, 'battle.json');
    await writeFile(configFile, JSON.stringify(config));
    const port = await new Promise(resolve => { const s = net.createServer().listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => resolve(p)); }); });
    const server = spawn('server/target/debug/common-ground-server', [], { env: { ...process.env, CG_BATTLE_CONFIG: configFile, CG_PLAYER_LOADOUTS: loadouts, CG_SERVER_PORT: String(port) }, stdio: ['ignore', 'pipe', 'pipe'] });
    const sockets = [];
    try {
      await raceWithTimeout(new Promise((resolve, reject) => { server.stdout.once('data', resolve); server.once('exit', code => reject(new Error(`server exited ${code}`))); }), 5000, () => { throw Error('startup timeout'); });
      for (let i = 0; i < 2; i++) {
        const ws = new WebSocket(`ws://127.0.0.1:${port}`); sockets.push(ws);
        const snapshot = await new Promise((resolve, reject) => { ws.onerror = reject; ws.onmessage = e => { const m = JSON.parse(e.data); if (m.type === 'snapshot') resolve(m); }; });
        for (const card of [...snapshot.private.hand, snapshot.private.preview, snapshot.private.companion].filter(Boolean)) {
          if (!definitions[card.kind]) continue;
          const def = definitions[card.kind];
          for (const field of ['display_name', 'category', 'target_mode', 'preview_type']) assert.equal(card[field], def[field], `${card.kind}.${field}`);
          assert.equal(card.cost, def.base_cost, `${card.kind}.cost`);
          observed.add(card.kind);
        }
      }
    } finally { for (const ws of sockets) ws.close(); server.kill(); }
  }
  assert.deepEqual([...observed].sort(), Object.keys(definitions).sort());
  console.log('PASS built-in catalog agrees with actual server snapshots for all three test cards');
} finally { await rm(dir, { recursive: true, force: true }); }
