import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp, readFile, writeFile, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';

const dir = await mkdtemp(join(tmpdir(), 'cg-growing-snowball-integration-'));
const config = flatBattleFixture(JSON.parse(await readFile('server/config/battle.json', 'utf8')));
Object.assign(config, {test_deck: Array(5).fill('growing_snowball'), mana_initial: 10,
  mana_regen_interval: 1e12, player_max_health: 2000, player_attack_range: 1});
config.test_card_levels.growing_snowball = 18;
const path = join(dir, 'battle.json');
await writeFile(path, JSON.stringify(config));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve => {
  const s = net.createServer().listen(0, '127.0.0.1', () => {
    const p = s.address().port; s.close(() => resolve(p));
  });
});
const server = spawn('server/target/debug/common-ground-server', [], {
  env: {...process.env, CG_SERVER_PORT: String(port), CG_BATTLE_CONFIG: path},
  stdio: ['ignore', 'pipe', 'pipe']
});
const sockets = [];
async function until(predicate, description) {
  for (let i = 0; i < 300; i++) { const value = predicate(); if (value) return value; await delay(20); }
  throw new Error(description);
}
async function connect() {
  const socket = new WebSocket(`ws://127.0.0.1:${port}`), frames = [];
  sockets.push(socket);
  socket.onmessage = event => {
    const frame = JSON.parse(event.data);
    if (frame.type === 'snapshot') {
      frames.push(frame);
      socket.send(JSON.stringify({type: 'ack', seq: frame.seq, token: frame.ack_token}));
    }
  };
  await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
  return {socket, frames};
}
try {
  await raceWithTimeout(new Promise((resolve, reject) => { server.stdout.once('data', resolve); server.once('exit', code => reject(Error(`server exited ${code}`))); }), 5000, () => { throw Error('server startup timeout'); });
  const a = await connect(), b = await connect();
  const initial = await until(() => a.frames.find(f => f.private?.hand?.length), 'initial hand');
  await until(() => b.frames.find(f => f.private?.hand?.length), 'peer initial hand');
  const card = initial.private.hand.find(c => c.kind === 'growing_snowball');
  assert(card);
  assert.equal(card.display_name, '雪球');
  assert.equal(card.preview_type, 'direction');
  const enemy = initial.players.find(p => p.id === 2);
  a.socket.send(JSON.stringify({type: 'cast_card', card_id: card.id, x: enemy.position.x, y: enemy.position.y}));
  const self = initial.players.find(p => p.id === 1);
  const length = Math.hypot(enemy.position.x-self.position.x, enemy.position.y-self.position.y);
  const distance = (length - 5 - enemy.hit_radius) / 1.045;
  const expected = Math.round(104 * Math.min(4, 1 + .261 * Math.min(12, Math.floor(distance/17.5))));
  const hit = frames => frames.find(f => f.players.find(p => p.id === 2)?.health === 2000 - expected);
  await until(() => hit(a.frames), 'caster did not receive calculated damage');
  await until(() => hit(b.frames), 'peer did not receive calculated damage');
  for (const client of [a,b]) await until(() => client.frames.some(f => f.area_visuals?.some(v => v.visual === 'snow_area')), 'snow area missing');
  for (const client of [a,b]) await until(() => client.frames.some(f => f.projectiles?.some(v => v.visual === 'snowball_snowman')), 'snowball snowman missing');
  console.log('PASS: two clients receive configured growing_snowball metadata, distance damage and snow area');
} finally {
  for (const socket of sockets) socket.close();
  server.kill();
  await rm(dir, {recursive: true, force: true});
}
