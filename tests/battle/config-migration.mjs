import {raceWithTimeout} from '../support/race-timeout.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp, readFile, writeFile, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
import {flatBattleFixture} from '../support/battle-config.mjs';

const dir = await mkdtemp(join(tmpdir(), 'cg-config-migration-'));
const raw = await readFile('server/config/battle.json');
const grouped = JSON.parse(raw);
const legacy = flatBattleFixture(grouped);
const port = () => new Promise(resolve => {
  const listener = net.createServer().listen(0, '127.0.0.1', () => {
    const value = listener.address().port;
    listener.close(() => resolve(value));
  });
});
async function snapshot(path) {
  const p = await port();
  const server = spawn('server/target/debug/common-ground-server', [], {
    env: {...process.env, CG_BATTLE_CONFIG: path, CG_SERVER_PORT: String(p)},
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let ws;
  try {
    await raceWithTimeout(new Promise((resolve, reject) => {
        server.stdout.on('data', chunk => {if (String(chunk).includes('listening')) resolve();});
        server.once('exit', code => reject(Error(`server exited ${code}`)));
      }), 5000, ()=>{throw Error('startup timeout');});
    ws = new WebSocket(`ws://127.0.0.1:${p}`);
    return await new Promise((resolve, reject) => {
      const timeout = setTimeout(() => reject(Error('snapshot timeout')), 5000);
      ws.onerror = reject;
      ws.onmessage = event => {
        const frame = JSON.parse(event.data);
        if (frame.type === 'snapshot') { clearTimeout(timeout); resolve(frame); }
      };
    });
  } finally {
    ws?.close();
    server.kill('SIGTERM');
    await new Promise(resolve => server.exitCode !== null ? resolve() : server.once('exit', resolve));
  }
}
try {
  const a = join(dir, 'grouped.json'), b = join(dir, 'legacy.json');
  await writeFile(a, raw);
  await writeFile(b, JSON.stringify(legacy));
  const [groupedFrame, legacyFrame] = [await snapshot(a), await snapshot(b)];
  const summary = frame => ({
    width: frame.width, height: frame.height,
    players: frame.players.map(p => ({position: p.position, health: p.health, max_health: p.max_health, speed: p.speed})),
    mana_max: frame.private.mana_max, move_cards: frame.private.move_cards,
  });
  assert.deepEqual(summary(groupedFrame), summary(legacyFrame));
  const expectedManaDifference = (groupedFrame.tick - legacyFrame.tick)
    / (60 * grouped.resources.mana_regen_interval);
  assert.ok(Math.abs(groupedFrame.private.mana - legacyFrame.private.mana - expectedManaDifference) < 1e-9,
    'mana regeneration must match after accounting for each snapshot tick');
  console.log('PASS: canonical grouped and independent flat configurations produce identical initial battle state');
} finally { await rm(dir, {recursive: true, force: true}); }
