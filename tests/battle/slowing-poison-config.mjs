import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp, readFile, writeFile, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';

const dir = await mkdtemp(join(tmpdir(), 'cg-slowing-poison-config-'));
const config = flatBattleFixture(JSON.parse(await readFile('server/config/battle.json', 'utf8')));
Object.assign(config, {test_deck: Array(5).fill('slowing_poison'), test_card_level: 18,
  test_card_levels: {poison: 18}, test_companions: [], mana_initial: 10,
  mana_regen_interval: 1e9, player_attack_range: 1, player_max_health: 5000});
config.card_definitions.slowing_poison.parameters.tick_growth = 0.2;
// Exercise the grouped schema through the real Server loader; legacy files
// retain their existing flat shape and the wire hash still covers raw bytes.
config.wizard = {player_max_health: config.player_max_health, player_attack_range: config.player_attack_range};
delete config.player_max_health;
delete config.player_attack_range;
config.resources = {mana_initial: config.mana_initial, mana_regen_interval: config.mana_regen_interval};
delete config.mana_initial;
delete config.mana_regen_interval;
const file = join(dir, 'battle.json');
await writeFile(file, JSON.stringify(config));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve => {
  const listener = net.createServer().listen(0, '127.0.0.1', () => {
    const value = listener.address().port;
    listener.close(() => resolve(value));
  });
});
const server = spawn('server/target/debug/common-ground-server', [], {
  env: {...process.env, CG_SERVER_PORT: String(port), CG_BATTLE_CONFIG: file},
  stdio: ['ignore', 'pipe', 'pipe'],
});
let socket;
async function until(fn, label) {
  for (let i = 0; i < 300; i++) {
    const value = fn();
    if (value) return value;
    await delay(20);
  }
  throw Error(`timeout: ${label}`);
}
try {
  await raceWithTimeout(new Promise((resolve, reject) => {
      server.stdout.on('data', data => { if (String(data).includes('listening')) resolve(); });
      server.once('exit', code => reject(Error(`server exited ${code}`)));
    }), 5000, ()=>{ throw Error('startup timeout'); });
  socket = new WebSocket(`ws://127.0.0.1:${port}`);
  const frames = [];
  socket.onmessage = event => {
    const frame = JSON.parse(event.data);
    if (frame.type === 'snapshot') {
      frames.push(frame);
      socket.send(JSON.stringify({type: 'ack', seq: frame.seq, token: frame.ack_token}));
    }
  };
  await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
  const initial = await until(() => frames.find(f => f.private?.hand?.length), 'initial snapshot');
  const card = initial.private.hand.find(c => c.kind === 'slowing_poison');
  assert(card);
  const target = initial.players.find(p => p.id !== 1);
  socket.send(JSON.stringify({type: 'cast_card', card_id: card.id, ...target.position}));
  await until(() => frames.some(f => f.players.find(p => p.id === target.id).health <= 4923), 'two ticks');
  const health = [...new Set(frames.map(f => f.players.find(p => p.id === target.id).health))];
  assert(health.includes(4965), `missing first 35 damage: ${health}`);
  assert(health.includes(4923), `missing second 42 damage: ${health}`);
  console.log('PASS: independent external slowing_poison tick growth affects authoritative battle');
} finally {
  socket?.close();
  server.kill('SIGTERM');
  await new Promise(resolve => server.exitCode !== null ? resolve() : server.once('exit', resolve));
  await rm(dir, {recursive: true, force: true});
}
